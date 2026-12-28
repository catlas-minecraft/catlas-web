use super::{
    WorldsModule,
    models::{World, WorldConfigUpdate, WorldInput},
};
use crate::modules::common::types::User;
use crate::{
    database::{self, DatabasePool},
    modules::common::support::{db_error, session_user},
    schema::core,
    tags::CatlasTags,
};
use diesel::{
    AsChangeset, ExpressionMethods, JoinOnDsl, OptionalExtension, QueryDsl, RunQueryDsl,
    insert_into,
};
use poem::{Result, http::StatusCode, session::Session, web::Data};
use poem_openapi::{OpenApi, param::Path, payload::Json};

#[derive(AsChangeset)]
#[diesel(table_name = core::worlds)]
struct WorldPatchRow {
    config_url: Option<String>,
    bluemap_url: Option<Option<String>>,
    bluemap_map: Option<Option<String>>,
}

#[OpenApi(prefix_path = "/", tag = CatlasTags::Entities)]
impl WorldsModule {
    #[oai(path = "/worlds", method = "get")]
    async fn list_worlds(&self, Data(pool): Data<&DatabasePool>) -> Result<Json<Vec<World>>> {
        let rows = database::blocking(pool, |c| {
            core::worlds::table
                .inner_join(
                    core::users::table.on(core::users::id.eq(core::worlds::created_by_user_id)),
                )
                .order_by(core::worlds::id)
                .select((
                    core::worlds::id,
                    core::worlds::slug,
                    core::worlds::name,
                    core::worlds::config_url,
                    core::worlds::bluemap_url,
                    core::worlds::bluemap_map,
                    core::worlds::created_at,
                    core::users::id,
                    core::users::user_id,
                    core::users::username,
                ))
                .load::<WorldRow>(c)
                .map_err(Into::into)
        })
        .await
        .map_err(db_error)?;
        Ok(Json(rows.into_iter().map(world_from_row).collect()))
    }

    #[oai(path = "/worlds/:worldSlug", method = "get")]
    async fn get_world(
        &self,
        #[oai(name = "worldSlug")] Path(slug): Path<String>,
        Data(pool): Data<&DatabasePool>,
    ) -> Result<Json<World>> {
        let row = database::blocking(pool, move |c| world_query(c, &slug))
            .await
            .map_err(db_error)?;
        row.map(world_from_row)
            .map(Json)
            .ok_or_else(|| poem::Error::from_status(StatusCode::NOT_FOUND))
    }

    #[oai(path = "/worlds", method = "post")]
    async fn create_world(
        &self,
        Json(input): Json<WorldInput>,
        session: &Session,
        Data(pool): Data<&DatabasePool>,
    ) -> Result<Json<World>> {
        let user = session_user(session, pool).await?;
        let config_url = validate_config_url(input.config_url)?;
        let bluemap_url = validate_optional_bluemap_url(input.bluemap_url)?;
        let bluemap_map = validate_optional_bluemap_map(input.bluemap_map)?;
        let slug = input.slug;
        let name = input.name.trim().to_owned();
        if !valid_slug(&slug) || name.chars().count() == 0 || name.chars().count() > 128 {
            return Err(poem::Error::from_status(StatusCode::BAD_REQUEST));
        }
        let row = database::blocking(pool, move |c| {
            insert_into(core::worlds::table)
                .values((
                    core::worlds::slug.eq(&slug),
                    core::worlds::name.eq(name),
                    core::worlds::config_url.eq(config_url),
                    core::worlds::bluemap_url.eq(bluemap_url),
                    core::worlds::bluemap_map.eq(bluemap_map),
                    core::worlds::created_by_user_id.eq(user),
                ))
                .execute(c)?;
            world_query(c, &slug)
        })
        .await
        .map_err(db_error)?;
        row.map(world_from_row)
            .map(Json)
            .ok_or_else(|| poem::Error::from_status(StatusCode::INTERNAL_SERVER_ERROR))
    }

    #[oai(path = "/worlds/:worldSlug", method = "patch")]
    async fn update_world_config(
        &self,
        #[oai(name = "worldSlug")] Path(slug): Path<String>,
        Json(input): Json<WorldConfigUpdate>,
        session: &Session,
        Data(pool): Data<&DatabasePool>,
    ) -> Result<Json<World>> {
        let user = session_user(session, pool).await?;
        if input.config_url.is_none() && input.bluemap_url.is_none() && input.bluemap_map.is_none()
        {
            return Err(poem::Error::from_status(StatusCode::BAD_REQUEST));
        }
        let config_url = input.config_url.map(validate_config_url).transpose()?;
        let bluemap_url = input
            .bluemap_url
            .map(validate_patch_bluemap_url)
            .transpose()?;
        let bluemap_map = input
            .bluemap_map
            .map(validate_patch_bluemap_map)
            .transpose()?;
        let patch = WorldPatchRow {
            config_url,
            bluemap_url,
            bluemap_map,
        };
        let row = database::blocking(pool, move |c| {
            let updated = diesel::update(
                core::worlds::table
                    .filter(core::worlds::slug.eq(&slug))
                    .filter(core::worlds::created_by_user_id.eq(user)),
            )
            .set(&patch)
            .execute(c)?;
            if updated == 0 {
                return Ok(None);
            }
            world_query(c, &slug)
        })
        .await
        .map_err(db_error)?;
        row.map(world_from_row)
            .map(Json)
            .ok_or_else(|| poem::Error::from_status(StatusCode::NOT_FOUND))
    }
}

fn validate_config_url(value: String) -> Result<String> {
    let template = value.trim();
    let url = template;
    let valid = url.parse::<poem::http::Uri>().is_ok_and(|uri| {
        (url.starts_with('/') && !url.starts_with("//"))
            || (matches!(uri.scheme_str(), Some("https" | "http")) && uri.host().is_some())
    });
    if !valid || url.contains(['{', '}', '\\']) || template.len() > 2048 {
        return Err(poem::Error::from_status(StatusCode::BAD_REQUEST));
    }
    Ok(template.to_owned())
}

fn validate_optional_bluemap_url(value: Option<String>) -> Result<Option<String>> {
    match value {
        None => Ok(None),
        Some(raw) => validate_patch_bluemap_url(raw),
    }
}

fn validate_patch_bluemap_url(value: String) -> Result<Option<String>> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    validate_config_url(trimmed.to_owned()).map(Some)
}

fn validate_optional_bluemap_map(value: Option<String>) -> Result<Option<String>> {
    match value {
        None => Ok(None),
        Some(raw) => validate_patch_bluemap_map(raw),
    }
}

fn validate_patch_bluemap_map(value: String) -> Result<Option<String>> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.len() > 128
        || trimmed.contains(['/', '\\'])
        || trimmed.contains("..")
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(poem::Error::from_status(StatusCode::BAD_REQUEST));
    }
    Ok(Some(trimmed.to_owned()))
}

fn valid_slug(value: &str) -> bool {
    let length = value.len();
    (1..=64).contains(&length)
        && value
            .as_bytes()
            .first()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && value
            .as_bytes()
            .last()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && value.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

type WorldRow = (
    i64,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    chrono::DateTime<chrono::Utc>,
    i64,
    String,
    String,
);
fn world_query(
    c: &mut database::DatabaseConnection,
    slug: &str,
) -> Result<Option<WorldRow>, database::DatabaseError> {
    core::worlds::table
        .inner_join(core::users::table.on(core::users::id.eq(core::worlds::created_by_user_id)))
        .filter(core::worlds::slug.eq(slug))
        .select((
            core::worlds::id,
            core::worlds::slug,
            core::worlds::name,
            core::worlds::config_url,
            core::worlds::bluemap_url,
            core::worlds::bluemap_map,
            core::worlds::created_at,
            core::users::id,
            core::users::user_id,
            core::users::username,
        ))
        .first(c)
        .optional()
        .map_err(Into::into)
}
fn world_from_row(row: WorldRow) -> World {
    World {
        id: row.0,
        slug: row.1,
        name: row.2,
        config_url: row.3,
        bluemap_url: row.4,
        bluemap_map: row.5,
        created_at: row.6,
        created_by: User {
            id: row.7,
            user_id: row.8,
            username: row.9,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{
        valid_slug, validate_config_url, validate_patch_bluemap_map, validate_patch_bluemap_url,
        world_from_row,
    };

    #[test]
    fn world_tiles_are_independent() {
        let world = |slug: &str, url: Option<&str>, bm: Option<&str>| {
            world_from_row((
                1,
                slug.into(),
                "World".into(),
                url.map(str::to_owned),
                bm.map(str::to_owned),
                bm.map(|_| "world".into()),
                chrono::Utc::now(),
                2,
                "user".into(),
                "User".into(),
            ))
        };
        let alpha = world("alpha", Some("/world.json"), Some("/bluemap"));
        assert_eq!(alpha.config_url.as_deref(), Some("/world.json"));
        assert_eq!(alpha.bluemap_url.as_deref(), Some("/bluemap"));
        assert_eq!(alpha.bluemap_map.as_deref(), Some("world"));
        let beta = world("beta", None, None);
        assert_eq!(beta.config_url, None);
        assert_eq!(beta.bluemap_url, None);
        assert_eq!(beta.bluemap_map, None);
    }

    #[test]
    fn validates_config_urls() {
        for url in ["/tiles/world.json", "https://example.org/world.json"] {
            assert_eq!(validate_config_url(url.into()).unwrap(), url);
        }
        for url in [
            "",
            "//host/world.json",
            "file:///world.json",
            "/{x}",
            "relative",
        ] {
            assert!(validate_config_url(url.into()).is_err());
        }
    }

    #[test]
    fn validates_bluemap_fields() {
        assert_eq!(
            validate_patch_bluemap_url("/bluemap".into()).unwrap(),
            Some("/bluemap".into())
        );
        assert_eq!(validate_patch_bluemap_url("  ".into()).unwrap(), None);
        assert!(validate_patch_bluemap_url("ftp://example.org".into()).is_err());

        assert_eq!(
            validate_patch_bluemap_map("world_nether".into()).unwrap(),
            Some("world_nether".into())
        );
        assert_eq!(validate_patch_bluemap_map("".into()).unwrap(), None);
        for bad in ["../secret", "a/b", "has space", "bad\nid"] {
            assert!(validate_patch_bluemap_map(bad.into()).is_err(), "{bad}");
        }
    }

    #[test]
    fn validates_world_slugs() {
        assert!(valid_slug("alpha-1"));
        assert!(valid_slug("a"));
        assert!(!valid_slug(""));
        assert!(!valid_slug("-alpha"));
        assert!(!valid_slug("alpha-"));
        assert!(!valid_slug("alpha--beta"));
        assert!(!valid_slug("Alpha"));
        assert!(!valid_slug(&"a".repeat(65)));
    }
}
