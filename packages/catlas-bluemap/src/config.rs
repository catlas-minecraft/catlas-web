use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Resolved BlueMap source URL and optional map ID.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueMapSource {
    /// Base URL or root-relative path of the BlueMap webroot (without trailing slash).
    pub base_url: String,
    /// Optional BlueMap map ID (for example, `"world"`). When `None`, uses the first map from `settings.json`.
    pub map: Option<String>,
}

impl BlueMapSource {
    pub fn new(base_url: impl Into<String>, map: Option<String>) -> Self {
        let base_url = base_url.into().trim().trim_end_matches('/').to_owned();
        let map = map.map(|m| m.trim().to_owned()).filter(|m| !m.is_empty());
        Self { base_url, map }
    }
}

/// Wire format used for hires 3D tiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TileFormat {
    /// BlueMap v3 Three.js `BufferGeometry` JSON (`tiles/0/...json`).
    #[default]
    V3Json,
    /// BlueMap v5 binary PRBM (`tiles/0/...prbm`).
    V5Prbm,
}

impl TileFormat {
    pub fn from_bluemap_version(version: &str) -> Self {
        let major = version
            .trim()
            .split('.')
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(3);
        if major >= 4 {
            Self::V5Prbm
        } else {
            Self::V3Json
        }
    }

    pub fn hires_extension(self) -> &'static str {
        match self {
            Self::V3Json => "json",
            Self::V5Prbm => "prbm",
        }
    }
}

/// Root BlueMap `settings.json`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RootSettings {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub maps: Vec<String>,
    #[serde(default = "default_min_zoom")]
    pub min_zoom_distance: f64,
    #[serde(default = "default_max_zoom")]
    pub max_zoom_distance: f64,
    #[serde(default = "default_hires_dist")]
    pub hires_slider_default: f64,
    #[serde(default = "default_lowres_dist")]
    pub lowres_slider_default: f64,
}

fn default_min_zoom() -> f64 {
    5.0
}
fn default_max_zoom() -> f64 {
    100_000.0
}
fn default_hires_dist() -> f64 {
    100.0
}
fn default_lowres_dist() -> f64 {
    2_000.0
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HiresSettings {
    pub tile_size: [i32; 2],
    #[serde(default = "default_scale")]
    pub scale: [f64; 2],
    #[serde(default)]
    pub translate: [f64; 2],
}

fn default_scale() -> [f64; 2] {
    [1.0, 1.0]
}

impl Default for HiresSettings {
    fn default() -> Self {
        Self {
            tile_size: [32, 32],
            scale: [1.0, 1.0],
            translate: [2.0, 2.0],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LowresSettings {
    pub tile_size: [i32; 2],
    #[serde(default = "default_lod_factor")]
    pub lod_factor: i32,
    #[serde(default = "default_lod_count")]
    pub lod_count: u8,
}

fn default_lod_factor() -> i32 {
    5
}
fn default_lod_count() -> u8 {
    3
}

impl Default for LowresSettings {
    fn default() -> Self {
        Self {
            tile_size: [500, 500],
            lod_factor: 5,
            lod_count: 3,
        }
    }
}

/// Per-map BlueMap `maps/<id>/settings.json`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapSettings {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub sorting: i32,
    #[serde(default)]
    pub hires: HiresSettings,
    #[serde(default)]
    pub lowres: LowresSettings,
    #[serde(default)]
    pub start_pos: [f64; 2],
    #[serde(default = "default_sky_color")]
    pub sky_color: [f32; 4],
    #[serde(default = "default_ambient_light")]
    pub ambient_light: f32,
}

fn default_sky_color() -> [f32; 4] {
    [0.49, 0.67, 1.0, 1.0]
}
fn default_ambient_light() -> f32 {
    0.1
}

impl Default for MapSettings {
    fn default() -> Self {
        Self {
            name: String::new(),
            sorting: 0,
            hires: HiresSettings::default(),
            lowres: LowresSettings::default(),
            start_pos: [0.0, 0.0],
            sky_color: default_sky_color(),
            ambient_light: default_ambient_light(),
        }
    }
}

impl MapSettings {
    /// World X/Z origin of hires tile `(tile_x, tile_z)`.
    /// Empirically verified against BlueMap v3: `world = local * scale + tile * tileSize * scale + translate`.
    pub fn hires_world_origin(&self, tile_x: i32, tile_z: i32) -> (f64, f64) {
        let wx = tile_x as f64 * self.hires.tile_size[0] as f64 * self.hires.scale[0]
            + self.hires.translate[0];
        let wz = tile_z as f64 * self.hires.tile_size[1] as f64 * self.hires.scale[1]
            + self.hires.translate[1];
        (wx, wz)
    }

    /// World-space width and depth of one hires tile.
    pub fn hires_tile_span(&self) -> (f64, f64) {
        (
            self.hires.tile_size[0] as f64 * self.hires.scale[0],
            self.hires.tile_size[1] as f64 * self.hires.scale[1],
        )
    }

    /// Hires tile indices containing world coordinate `(world_x, world_z)`.
    pub fn world_to_hires_tile(&self, world_x: f64, world_z: f64) -> (i32, i32) {
        let (span_x, span_z) = self.hires_tile_span();
        let tx = ((world_x - self.hires.translate[0]) / span_x).floor() as i32;
        let tz = ((world_z - self.hires.translate[1]) / span_z).floor() as i32;
        (tx, tz)
    }

    /// Blocks per cell for a lowres LOD level (`lod >= 1`).
    pub fn lowres_cell_size(&self, lod: u8) -> f64 {
        let factor = self.lowres.lod_factor.max(1) as f64;
        factor.powi(lod.saturating_sub(1) as i32)
    }

    /// World-space span of a single lowres tile at `lod >= 1`.
    pub fn lowres_tile_span(&self, lod: u8) -> (f64, f64) {
        let cell = self.lowres_cell_size(lod);
        (
            self.lowres.tile_size[0] as f64 * cell,
            self.lowres.tile_size[1] as f64 * cell,
        )
    }

    /// World X/Z origin of lowres tile `(lod, tile_x, tile_z)`.
    pub fn lowres_world_origin(&self, lod: u8, tile_x: i32, tile_z: i32) -> (f64, f64) {
        let (span_x, span_z) = self.lowres_tile_span(lod);
        (tile_x as f64 * span_x, tile_z as f64 * span_z)
    }

    /// Lowres tile indices containing world coordinate `(world_x, world_z)` at `lod >= 1`.
    pub fn world_to_lowres_tile(&self, lod: u8, world_x: f64, world_z: f64) -> (i32, i32) {
        let (span_x, span_z) = self.lowres_tile_span(lod);
        (
            (world_x / span_x).floor() as i32,
            (world_z / span_z).floor() as i32,
        )
    }
}

/// Identifies a BlueMap tile at a specific LOD (`0` = hires, `1..=lodCount` = lowres).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TileCoord {
    pub lod: u8,
    pub x: i32,
    pub z: i32,
}

impl TileCoord {
    pub const fn new(lod: u8, x: i32, z: i32) -> Self {
        Self { lod, x, z }
    }
}

/// Formats a tile coordinate using BlueMap's digit-split directory layout.
///
/// Examples:
/// - `('x', 0)` -> `"x0"`
/// - `('x', -1)` -> `"x-1"`
/// - `('x', 10)` -> `"x1/0"`
/// - `('x', -10)` -> `"x-1/0"`
/// - `('z', 123)` -> `"z1/2/3"`
pub fn format_tile_coord(axis: char, coord: i32) -> String {
    let mut out = String::with_capacity(12);
    out.push(axis);
    let negative = coord < 0;
    let abs = coord.unsigned_abs().to_string();
    let mut chars = abs.chars();
    if negative {
        out.push('-');
    }
    if let Some(first) = chars.next() {
        out.push(first);
    }
    for ch in chars {
        out.push('/');
        out.push(ch);
    }
    out
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("BlueMap base URL is empty")]
    EmptyBaseUrl,
    #[error("BlueMap settings contain no maps")]
    NoMapsAvailable,
    #[error("BlueMap map '{0}' not found in settings.json")]
    UnknownMap(String),
}

/// URL builder for a resolved BlueMap webroot and map ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlueMapEndpoints {
    base_url: String,
    map_id: String,
    format: TileFormat,
}

impl BlueMapEndpoints {
    pub fn root_settings_url(base_url: &str) -> Result<String, ConfigError> {
        let base = base_url.trim().trim_end_matches('/');
        if base.is_empty() {
            return Err(ConfigError::EmptyBaseUrl);
        }
        Ok(format!("{base}/settings.json"))
    }

    pub fn resolve(source: &BlueMapSource, root: &RootSettings) -> Result<Self, ConfigError> {
        let base = source.base_url.trim().trim_end_matches('/');
        if base.is_empty() {
            return Err(ConfigError::EmptyBaseUrl);
        }
        let map_id = match &source.map {
            Some(requested) => {
                if !root.maps.is_empty() && !root.maps.iter().any(|m| m == requested) {
                    return Err(ConfigError::UnknownMap(requested.clone()));
                }
                requested.clone()
            }
            None => root
                .maps
                .first()
                .cloned()
                .ok_or(ConfigError::NoMapsAvailable)?,
        };
        let format = TileFormat::from_bluemap_version(&root.version);
        Ok(Self {
            base_url: base.to_owned(),
            map_id,
            format,
        })
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn map_id(&self) -> &str {
        &self.map_id
    }

    pub fn format(&self) -> TileFormat {
        self.format
    }

    pub fn map_settings_url(&self) -> String {
        format!("{}/maps/{}/settings.json", self.base_url, self.map_id)
    }

    pub fn textures_url(&self) -> String {
        format!("{}/maps/{}/textures.json", self.base_url, self.map_id)
    }

    pub fn hires_tile_url(&self, x: i32, z: i32) -> String {
        let xp = format_tile_coord('x', x);
        let zp = format_tile_coord('z', z);
        let ext = self.format.hires_extension();
        format!(
            "{}/maps/{}/tiles/0/{xp}/{zp}.{ext}",
            self.base_url, self.map_id
        )
    }

    pub fn lowres_tile_url(&self, lod: u8, x: i32, z: i32) -> String {
        let xp = format_tile_coord('x', x);
        let zp = format_tile_coord('z', z);
        format!(
            "{}/maps/{}/tiles/{lod}/{xp}/{zp}.png",
            self.base_url, self.map_id
        )
    }
}
