use crate::{
    database::{DatabaseConnection, DatabaseError},
    schema::core,
};
use catlas_api_types::{HistoryEntity, HistoryEntry};
use diesel::{
    ExpressionMethods, QueryDsl, RunQueryDsl, sql_query,
    sql_types::{BigInt, Jsonb},
};

#[allow(clippy::redundant_field_names)]
#[derive(diesel::QueryableByName)]
struct Row {
    #[diesel(sql_type=Jsonb)]
    data: serde_json::Value,
}

fn query<T: serde::de::DeserializeOwned>(
    c: &mut DatabaseConnection,
    sql: &str,
    world: i64,
    key: i64,
) -> Result<Vec<T>, DatabaseError> {
    sql_query(sql)
        .bind::<BigInt, _>(world)
        .bind::<BigInt, _>(key)
        .load::<Row>(c)?
        .into_iter()
        .map(|r| Ok(serde_json::from_value(r.data)?))
        .collect()
}

pub(crate) fn summary(
    c: &mut DatabaseConnection,
    world: i64,
    before: Option<i64>,
) -> Result<Vec<HistoryEntry>, DatabaseError> {
    query(
        c,
        include_str!("summary.sql"),
        world,
        before.unwrap_or(i64::MAX),
    )
}

pub(crate) fn diff(
    c: &mut DatabaseConnection,
    world: i64,
    id: i64,
) -> Result<Vec<HistoryEntity>, DatabaseError> {
    let published = core::changesets::table
        .filter(core::changesets::world_id.eq(world))
        .filter(core::changesets::status.eq("published"))
        .filter(core::changesets::id.eq(id))
        .count()
        .get_result::<i64>(c)?;
    if published == 0 {
        return Err(std::io::Error::other("changeset not found").into());
    }
    query(c, include_str!("history.sql"), world, id)
}
