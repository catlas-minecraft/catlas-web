//! BlueMap 3D map decoder, tile planner, WebGL2 renderer, and GPUI view for Catlas.

pub mod camera;
pub mod config;
pub mod format;
pub mod math;
pub mod scene;
pub mod tiles;

#[cfg(target_arch = "wasm32")]
mod gl;
#[cfg(target_arch = "wasm32")]
mod loader;
#[cfg(target_arch = "wasm32")]
mod widget;

pub use camera::{BlueMapCamera, BlueMapProjection};
pub use config::{
    BlueMapEndpoints, BlueMapSource, HiresSettings, LowresSettings, MapSettings, RootSettings,
    TileCoord, TileFormat, format_tile_coord,
};
pub use format::{
    DecodedHiresMesh, DecodedLowresTile, FormatError, HIRES_VERTEX_FLOATS, HeightGrid,
    LOWRES_VERTEX_FLOATS, MaterialAtlasEntry, TextureAtlas,
};
pub use math::{Mat4, Ray, Vec3, triangulate_polygon_xz};
pub use scene::{
    Area3D, BlueMapOverlay, HeightLookup, Line3D, Marker3D, OverlayMeshData, ProjectedMarker,
    build_overlay_meshes, hit_test, project_markers, resolve_y,
};
pub use tiles::{RenderDistances, TilePlan, plan_visible_tiles};

#[cfg(target_arch = "wasm32")]
pub use widget::{BlueMapEvent, BlueMapView};
