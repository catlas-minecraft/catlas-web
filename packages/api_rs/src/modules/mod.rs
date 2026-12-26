pub mod auth;
pub mod changesets;
pub(crate) mod common;
pub mod nodes;
pub mod relations;
pub mod users;
pub mod viewport;
pub mod ways;
pub mod worlds;

#[cfg(test)]
mod tests;

pub use catlas_api_types::Nullable;
pub use changesets::ChangesetsModule;
pub use changesets::models::{Changeset, ChangesetInput};
pub use common::types::{
    DeleteInput, GeometryKind, IdVersion, Node, NodeInput, NodePatch, Point, Relation,
    RelationInput, RelationMember, RelationPatch, User, Way, WayInput, WayPatch,
};
pub use nodes::NodesModule;
pub use relations::RelationsModule;
pub use users::UsersModule;
pub use viewport::ViewportModule;
pub use viewport::models::Viewport;
pub use ways::WaysModule;
pub use worlds::WorldsModule;
pub use worlds::models::{World, WorldInput};

use poem_openapi::ApiResponse;

#[derive(ApiResponse)]
pub enum NoContent {
    #[oai(status = 204)]
    NoContent,
}
