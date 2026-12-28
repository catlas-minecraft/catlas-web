pub mod lowres_png;
pub mod v3_json;
pub mod v5_prbm;

use crate::config::{HiresSettings, TileFormat};
use thiserror::Error;

/// Floats per vertex in [`DecodedHiresMesh`]:
/// `pos[3] + normal[3] + color[3] + uv[2] + uv_rect[4] + light_ao[3] = 18`.
pub const HIRES_VERTEX_FLOATS: usize = 18;

/// Floats per vertex in [`DecodedLowresTile`]:
/// `pos[3] + normal[3] + color[3] + blocklight[1] = 10`.
pub const LOWRES_VERTEX_FLOATS: usize = 10;

#[derive(Debug, Error)]
pub enum FormatError {
    #[error("failed to parse JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("failed to decode PNG: {0}")]
    Png(String),
    #[error("failed to decode base64 texture: {0}")]
    Base64(String),
    #[error("invalid tile data: {0}")]
    InvalidData(String),
    #[error("unsupported tile format: {0}")]
    UnsupportedFormat(String),
}

/// UV rectangle and blend metadata for a single material inside [`TextureAtlas`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialAtlasEntry {
    /// `[u0, v0, du, dv]` normalized to `[0, 1]` inside the atlas.
    pub uv_rect: [f32; 4],
    pub half_transparent: bool,
    pub fallback_color: [f32; 4],
}

/// Single-texture RGBA8 atlas packed from BlueMap's `textures.json`.
#[derive(Clone, Debug)]
pub struct TextureAtlas {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub materials: Vec<MaterialAtlasEntry>,
}

impl TextureAtlas {
    pub fn material(&self, index: usize) -> MaterialAtlasEntry {
        self.materials
            .get(index)
            .copied()
            .unwrap_or(MaterialAtlasEntry {
                uv_rect: [0.0, 0.0, 0.0, 0.0],
                half_transparent: false,
                fallback_color: [1.0, 0.0, 1.0, 1.0],
            })
    }
}

/// Decoded hires 3D tile geometry ready for WebGL2 upload.
#[derive(Clone, Debug)]
pub struct DecodedHiresMesh {
    pub tile_x: i32,
    pub tile_z: i32,
    /// World X/Z origin of vertex `(0, _, 0)` in this tile.
    pub origin_x: f64,
    pub origin_z: f64,
    pub span_x: f64,
    pub span_z: f64,
    /// Interleaved vertices (`HIRES_VERTEX_FLOATS` floats each) for opaque/cutout geometry.
    pub opaque: Vec<f32>,
    /// Interleaved vertices (`HIRES_VERTEX_FLOATS` floats each) for half-transparent geometry.
    pub transparent: Vec<f32>,
    /// Approximate average surface Y sampled from tile vertices (useful for camera target fallback).
    pub average_y: Option<f64>,
}

impl DecodedHiresMesh {
    pub fn opaque_vertex_count(&self) -> usize {
        self.opaque.len() / HIRES_VERTEX_FLOATS
    }

    pub fn transparent_vertex_count(&self) -> usize {
        self.transparent.len() / HIRES_VERTEX_FLOATS
    }
}

/// Per-cell surface height map extracted from a BlueMap lowres PNG tile.
#[derive(Clone, Debug)]
pub struct HeightGrid {
    pub width: usize,
    pub depth: usize,
    pub origin_x: f64,
    pub origin_z: f64,
    pub cell_size: f64,
    /// Surface Y (`block_y + 1.0`) for each valid cell, `None` for transparent/empty cells.
    pub heights: Vec<Option<f32>>,
}

impl HeightGrid {
    /// Samples surface height at world coordinate `(world_x, world_z)` if covered by this grid.
    pub fn sample(&self, world_x: f64, world_z: f64) -> Option<f64> {
        let gx = ((world_x - self.origin_x) / self.cell_size).floor() as isize;
        let gz = ((world_z - self.origin_z) / self.cell_size).floor() as isize;
        if gx < 0 || gz < 0 || gx >= self.width as isize || gz >= self.depth as isize {
            return None;
        }
        self.heights[gz as usize * self.width + gx as usize].map(f64::from)
    }
}

/// Decoded lowres heightmap tile mesh and height lookup grid.
#[derive(Clone, Debug)]
pub struct DecodedLowresTile {
    pub lod: u8,
    pub tile_x: i32,
    pub tile_z: i32,
    pub origin_x: f64,
    pub origin_z: f64,
    pub span_x: f64,
    pub span_z: f64,
    /// Interleaved vertices (`LOWRES_VERTEX_FLOATS` floats each).
    pub vertices: Vec<f32>,
    pub height_grid: HeightGrid,
}

impl DecodedLowresTile {
    pub fn vertex_count(&self) -> usize {
        self.vertices.len() / LOWRES_VERTEX_FLOATS
    }
}

/// Dispatches hires tile decoding by [`TileFormat`], enabling drop-in BlueMap v5 PRBM support.
pub fn decode_hires_tile(
    format: TileFormat,
    bytes: &[u8],
    tile_x: i32,
    tile_z: i32,
    settings: &HiresSettings,
    atlas: &TextureAtlas,
) -> Result<DecodedHiresMesh, FormatError> {
    match format {
        TileFormat::V3Json => v3_json::decode_hires_v3_json(bytes, tile_x, tile_z, settings, atlas),
        TileFormat::V5Prbm => v5_prbm::decode_hires_v5_prbm(bytes, tile_x, tile_z, settings, atlas),
    }
}
