use crate::camera::BlueMapCamera;
use crate::config::{MapSettings, TileCoord};

/// The entire active detail set must fit on the GPU, even with small tiles.
pub(crate) const HIRES_TILE_CAPACITY: usize = 160;

/// Optional per-browser overrides in blocks. Missing values follow the current world.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct RenderDistances {
    pub detail: Option<u16>,
    pub terrain: Option<u16>,
}

impl RenderDistances {
    pub fn resolve(self, detail: f64, terrain: f64) -> (f64, f64) {
        (
            self.detail.map_or(detail, f64::from).clamp(64.0, 200.0),
            self.terrain
                .map_or(terrain, f64::from)
                .clamp(800.0, 4_000.0),
        )
    }
}

/// Prioritized list of tiles to ensure loaded for the current camera view.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TilePlan {
    /// Closest-first hires `(tile_x, tile_z)` coordinates.
    pub hires: Vec<(i32, i32)>,
    /// Closest-first lowres tiles (`lod >= 1`).
    pub lowres: Vec<TileCoord>,
}

/// Computes the visible hires and lowres tiles sorted by distance from `camera.target`.
pub fn plan_visible_tiles(
    camera: &BlueMapCamera,
    settings: &MapSettings,
    hires_radius: f64,
    lowres_radius: f64,
) -> TilePlan {
    let mut plan = TilePlan::default();

    // Load hires tiles when zoomed close enough to appreciate block detail.
    if camera.distance <= (hires_radius * 4.5).max(520.0) {
        let effective_hires = hires_radius.clamp(64.0, 224.0);
        let (min_hx, min_hz) = settings.world_to_hires_tile(
            camera.target.x - effective_hires,
            camera.target.z - effective_hires,
        );
        let (max_hx, max_hz) = settings.world_to_hires_tile(
            camera.target.x + effective_hires,
            camera.target.z + effective_hires,
        );
        let (span_x, span_z) = settings.hires_tile_span();
        let radius_sq = (effective_hires + span_x.hypot(span_z) * 0.5).powi(2);

        let mut scored = Vec::new();
        for tz in min_hz..=max_hz {
            for tx in min_hx..=max_hx {
                let (ox, oz) = settings.hires_world_origin(tx, tz);
                let cx = ox + span_x * 0.5;
                let cz = oz + span_z * 0.5;
                let dx = cx - camera.target.x;
                let dz = cz - camera.target.z;
                let d2 = dx * dx + dz * dz;
                if d2 <= radius_sq {
                    scored.push((d2, (tx, tz)));
                }
            }
        }
        scored.sort_by(|a, b| a.0.total_cmp(&b.0));
        plan.hires = scored
            .into_iter()
            .take(HIRES_TILE_CAPACITY)
            .map(|(_, t)| t)
            .collect();
    }

    // Choose the appropriate lowres LOD based on camera distance so distant views stay fast.
    let lod_count = settings.lowres.lod_count.max(1);
    let lod = if camera.distance < 650.0 {
        1
    } else if camera.distance < 2_500.0 && lod_count >= 2 {
        2
    } else {
        lod_count
    };

    let effective_lowres = (lowres_radius.max(camera.distance * 3.0)).clamp(600.0, 6_000.0);
    let (min_lx, min_lz) = settings.world_to_lowres_tile(
        lod,
        camera.target.x - effective_lowres,
        camera.target.z - effective_lowres,
    );
    let (max_lx, max_lz) = settings.world_to_lowres_tile(
        lod,
        camera.target.x + effective_lowres,
        camera.target.z + effective_lowres,
    );
    let (lspan_x, lspan_z) = settings.lowres_tile_span(lod);
    let mut lowres_scored = Vec::new();
    for tz in min_lz..=max_lz {
        for tx in min_lx..=max_lx {
            let (ox, oz) = settings.lowres_world_origin(lod, tx, tz);
            let cx = ox + lspan_x * 0.5;
            let cz = oz + lspan_z * 0.5;
            let d2 = (cx - camera.target.x).powi(2) + (cz - camera.target.z).powi(2);
            lowres_scored.push((d2, TileCoord::new(lod, tx, tz)));
        }
    }
    lowres_scored.sort_by(|a, b| a.0.total_cmp(&b.0));
    plan.lowres = lowres_scored.into_iter().take(25).map(|(_, t)| t).collect();

    plan
}
