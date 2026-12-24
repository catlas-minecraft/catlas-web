use super::{
    WorldsModule,
    models::{World, WorldInput, WorldTileUpdate},
};
use crate::modules::common::types::User;
use crate::{
    database::{self, DatabasePool},
    modules::common::support::{db_error, session_user},
    schema::core,
    tags::CatlasTags,
};
use diesel::{ExpressionMethods, JoinOnDsl, OptionalExtension, QueryDsl, RunQueryDsl, insert_into};
use poem::{Result, http::StatusCode, session::Session, web::Data};
use poem_openapi::{OpenApi, param::Path, payload::Json};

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
                    core::worlds::tile_url,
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
        let tile_url = input.tile_url.map(validate_tile_url).transpose()?;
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
                    core::worlds::tile_url.eq(tile_url),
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
    async fn update_world_tiles(
        &self,
        #[oai(name = "worldSlug")] Path(slug): Path<String>,
        Json(input): Json<WorldTileUpdate>,
        session: &Session,
        Data(pool): Data<&DatabasePool>,
    ) -> Result<Json<World>> {
        let user = session_user(session, pool).await?;
        let tile_url = validate_tile_url(input.tile_url)?;
        let row = database::blocking(pool, move |c| {
            let updated = diesel::update(
                core::worlds::table
                    .filter(core::worlds::slug.eq(&slug))
                    .filter(core::worlds::created_by_user_id.eq(user)),
            )
            .set(core::worlds::tile_url.eq(tile_url))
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

fn validate_tile_url(value: String) -> Result<String> {
    let template = value.trim();
    let url = template
        .replace("{x}", "0")
        .replace("{y}", "0")
        .replace("{z}", "0");
    let valid = url.parse::<poem::http::Uri>().is_ok_and(|uri| {
        (url.starts_with('/') && !url.starts_with("//"))
            || (matches!(uri.scheme_str(), Some("https" | "http")) && uri.host().is_some())
    });
    if !valid
        || !template.contains("{x}")
        || !template.contains("{y}")
        || url.contains(['{', '}', '\\'])
        || template.len() > 2048
    {
        return Err(poem::Error::from_status(StatusCode::BAD_REQUEST));
    }
    Ok(template.to_owned())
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
            core::worlds::tile_url,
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
        tile_url: row
            .3
            .unwrap_or_else(|| format!("/tiles/{}/{{z}}/{{x}}/{{y}}.png", row.1)),
        slug: row.1,
        name: row.2,
        created_at: row.4,
        created_by: User {
            id: row.5,
            user_id: row.6,
            username: row.7,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{valid_slug, validate_tile_url, world_from_row};

    #[test]
    fn world_tiles_are_independent() {
        let world = |slug: &str, url: Option<&str>| {
            world_from_row((
                1,
                slug.into(),
                "World".into(),
                url.map(str::to_owned),
                chrono::Utc::now(),
                2,
                "user".into(),
                "User".into(),
            ))
        };
        assert_eq!(
            world("alpha", Some("https://example.org/{x}.{y}.gif")).tile_url,
            "https://example.org/{x}.{y}.gif"
        );
        assert_eq!(
            world("beta", Some("/other/{z}/{x}/{y}.png")).tile_url,
            "/other/{z}/{x}/{y}.png"
        );
        assert_eq!(
            world("gamma", None).tile_url,
            "/tiles/gamma/{z}/{x}/{y}.png"
        );
    }

    #[test]
    fn validates_tile_templates() {
        for url in ["/tiles/{x}.{y}.gif", "https://example.org/{z}/{x}/{y}.png"] {
            assert_eq!(validate_tile_url(url.into()).unwrap(), url);
        }
        for url in [
            "",
            "/tiles/{x}",
            "//host/{x}/{y}",
            "file://host/{x}/{y}",
            "/{bad}/{x}/{y}",
        ] {
            assert!(validate_tile_url(url.into()).is_err());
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
