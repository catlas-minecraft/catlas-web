use crate::camera::BlueMapCamera;
use crate::math::{
    Vec3, distance_point_to_segment_2d, point_in_polygon_2d, triangulate_polygon_xz,
};

/// Terrain height query interface used to lift `y == 0` 2D-placed features above the ground.
pub trait HeightLookup {
    fn height_at(&self, x: f64, z: f64) -> Option<f64>;
}

impl HeightLookup for () {
    fn height_at(&self, _x: f64, _z: f64) -> Option<f64> {
        None
    }
}

/// Resolves the 3D Y elevation for a Catlas entity vertex.
///
/// Entities created in the 2D editor often store `mc_y = 0.0`. When `snap_when_zero` is enabled
/// and `y.abs() < 1e-6`, samples the loaded terrain surface height (+ `lift`) so markers, lines,
/// and areas remain visible above ground instead of being buried underground.
pub fn resolve_y(
    y: f64,
    x: f64,
    z: f64,
    snap_when_zero: bool,
    lift: f64,
    heights: &dyn HeightLookup,
) -> f64 {
    if snap_when_zero && y.abs() < 1e-6 {
        heights.height_at(x, z).unwrap_or(64.0) + lift
    } else {
        y + lift
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Marker3D {
    pub id: u64,
    pub pos: Vec3,
    pub snap_when_zero: bool,
    pub color: u32,
    pub label: Option<String>,
    pub category: Option<String>,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line3D {
    pub id: u64,
    pub points: Vec<Vec3>,
    pub snap_when_zero: bool,
    pub color: u32,
    pub width: f32,
    pub label: Option<String>,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Area3D {
    pub id: u64,
    pub ring: Vec<Vec3>,
    pub snap_when_zero: bool,
    pub color: u32,
    pub label: Option<String>,
    pub selected: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BlueMapOverlay {
    pub markers: Vec<Marker3D>,
    pub lines: Vec<Line3D>,
    pub areas: Vec<Area3D>,
}

/// Interleaved `pos[3] + rgba[4]` = 7 floats per vertex for 3D WebGL overlay rendering.
pub const OVERLAY_VERTEX_FLOATS: usize = 7;

#[derive(Clone, Debug, Default)]
pub struct OverlayMeshData {
    /// Triangle list (`OVERLAY_VERTEX_FLOATS` floats per vertex): translucent area fills & wide ribbons.
    pub triangles: Vec<f32>,
    /// Line segment pairs (`OVERLAY_VERTEX_FLOATS` floats per vertex): outlines, polylines, marker stems.
    pub lines: Vec<f32>,
}

fn rgb_to_rgba(rgb: u32, alpha: f32) -> [f32; 4] {
    let r = ((rgb >> 16) & 0xff) as f32 / 255.0;
    let g = ((rgb >> 8) & 0xff) as f32 / 255.0;
    let b = (rgb & 0xff) as f32 / 255.0;
    [r, g, b, alpha]
}

/// Builds floating-origin-relative 3D geometry for Catlas markers, lines, and areas.
pub fn build_overlay_meshes(
    overlay: &BlueMapOverlay,
    origin: Vec3,
    heights: &dyn HeightLookup,
) -> OverlayMeshData {
    let mut out = OverlayMeshData::default();

    let push_v = |buf: &mut Vec<f32>, p: Vec3, rgba: [f32; 4]| {
        buf.extend_from_slice(&[
            (p.x - origin.x) as f32,
            (p.y - origin.y) as f32,
            (p.z - origin.z) as f32,
            rgba[0],
            rgba[1],
            rgba[2],
            rgba[3],
        ]);
    };

    // Areas: translucent filled polygon + crisp perimeter outline.
    for area in &overlay.areas {
        if area.ring.len() < 3 {
            continue;
        }
        let resolved: Vec<Vec3> = area
            .ring
            .iter()
            .map(|p| {
                let y = resolve_y(p.y, p.x, p.z, area.snap_when_zero, 0.8, heights);
                Vec3::new(p.x, y, p.z)
            })
            .collect();
        let ring_2d: Vec<(f64, f64)> = resolved.iter().map(|p| (p.x, p.z)).collect();
        let fill_rgba = rgb_to_rgba(area.color, if area.selected { 0.42 } else { 0.28 });
        for [i0, i1, i2] in triangulate_polygon_xz(&ring_2d) {
            push_v(&mut out.triangles, resolved[i0], fill_rgba);
            push_v(&mut out.triangles, resolved[i1], fill_rgba);
            push_v(&mut out.triangles, resolved[i2], fill_rgba);
        }
        let stroke_rgba = rgb_to_rgba(area.color, 0.95);
        for i in 0..resolved.len() {
            let a = resolved[i];
            let b = resolved[(i + 1) % resolved.len()];
            push_v(&mut out.lines, a, stroke_rgba);
            push_v(&mut out.lines, b, stroke_rgba);
        }
    }

    // Lines: ribbon triangles (visible thickness in WebGL2 where lineWidth is clamped to 1px) + center stroke.
    for line in &overlay.lines {
        if line.points.len() < 2 {
            continue;
        }
        let resolved: Vec<Vec3> = line
            .points
            .iter()
            .map(|p| {
                let y = resolve_y(p.y, p.x, p.z, line.snap_when_zero, 1.2, heights);
                Vec3::new(p.x, y, p.z)
            })
            .collect();
        let rgba = rgb_to_rgba(line.color, 0.95);
        let half_w = (line.width.max(1.0) as f64) * 0.25;
        for pair in resolved.windows(2) {
            let a = pair[0];
            let b = pair[1];
            push_v(&mut out.lines, a, rgba);
            push_v(&mut out.lines, b, rgba);

            let dir = Vec3::new(b.x - a.x, 0.0, b.z - a.z);
            let len = dir.length();
            if len > 1e-6 {
                let side = Vec3::new(-dir.z / len, 0.0, dir.x / len) * half_w;
                let a0 = a - side;
                let a1 = a + side;
                let b0 = b - side;
                let b1 = b + side;
                push_v(&mut out.triangles, a0, rgba);
                push_v(&mut out.triangles, a1, rgba);
                push_v(&mut out.triangles, b1, rgba);
                push_v(&mut out.triangles, a0, rgba);
                push_v(&mut out.triangles, b1, rgba);
                push_v(&mut out.triangles, b0, rgba);
            }
        }
    }

    // Markers: vertical beacon stem from surface up to pin head.
    for marker in &overlay.markers {
        let base_y = resolve_y(
            marker.pos.y,
            marker.pos.x,
            marker.pos.z,
            marker.snap_when_zero,
            0.2,
            heights,
        );
        let top_y = base_y + if marker.selected { 12.0 } else { 8.0 };
        let rgba = rgb_to_rgba(marker.color, 0.95);
        push_v(
            &mut out.lines,
            Vec3::new(marker.pos.x, base_y, marker.pos.z),
            rgba,
        );
        push_v(
            &mut out.lines,
            Vec3::new(marker.pos.x, top_y, marker.pos.z),
            rgba,
        );
    }

    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProjectedMarker {
    pub id: u64,
    pub screen_x: f64,
    pub screen_y: f64,
    pub depth: f64,
    pub color: u32,
    pub label: Option<String>,
    pub selected: bool,
}

/// Projects Catlas 3D markers into logical screen coordinates for crisp GPUI overlay painting.
pub fn project_markers(
    camera: &BlueMapCamera,
    overlay: &BlueMapOverlay,
    heights: &dyn HeightLookup,
) -> Vec<ProjectedMarker> {
    let mut out = Vec::with_capacity(overlay.markers.len());
    for marker in &overlay.markers {
        let top_y = resolve_y(
            marker.pos.y,
            marker.pos.x,
            marker.pos.z,
            marker.snap_when_zero,
            if marker.selected { 12.2 } else { 8.2 },
            heights,
        );
        let world = Vec3::new(marker.pos.x, top_y, marker.pos.z);
        if let Some((sx, sy, depth)) = camera.project(world)
            && sx >= -32.0
            && sy >= -32.0
            && sx <= camera.size.0 + 32.0
            && sy <= camera.size.1 + 32.0
        {
            out.push(ProjectedMarker {
                id: marker.id,
                screen_x: sx,
                screen_y: sy,
                depth,
                color: marker.color,
                label: marker.label.clone(),
                selected: marker.selected,
            });
        }
    }
    // Paint farthest first so closer / selected markers stay on top.
    out.sort_by(|a, b| {
        a.selected
            .cmp(&b.selected)
            .then_with(|| b.depth.total_cmp(&a.depth))
    });
    out
}

/// Hit-tests Catlas features at logical screen position `(sx, sy)` in priority order:
/// markers -> lines -> areas.
pub fn hit_test(
    camera: &BlueMapCamera,
    sx: f64,
    sy: f64,
    overlay: &BlueMapOverlay,
    heights: &dyn HeightLookup,
) -> Option<u64> {
    // 1. Projected markers (closest to cursor within 14px radius)
    let markers = project_markers(camera, overlay, heights);
    let mut best_marker: Option<(f64, u64)> = None;
    for m in &markers {
        let dist = (sx - m.screen_x).hypot(sy - m.screen_y);
        if dist <= 14.0 && best_marker.is_none_or(|(best_d, _)| dist < best_d) {
            best_marker = Some((dist, m.id));
        }
    }
    if let Some((_, id)) = best_marker {
        return Some(id);
    }

    // 2. Projected line segments (within 10px)
    let mut best_line: Option<(f64, u64)> = None;
    for line in &overlay.lines {
        if line.points.len() < 2 {
            continue;
        }
        let projected: Vec<Option<(f64, f64)>> = line
            .points
            .iter()
            .map(|p| {
                let y = resolve_y(p.y, p.x, p.z, line.snap_when_zero, 1.2, heights);
                camera
                    .project(Vec3::new(p.x, y, p.z))
                    .map(|(x, y, _)| (x, y))
            })
            .collect();
        for pair in projected.windows(2) {
            if let (Some(a), Some(b)) = (pair[0], pair[1]) {
                let dist = distance_point_to_segment_2d((sx, sy), a, b);
                if dist <= 10.0 && best_line.is_none_or(|(best_d, _)| dist < best_d) {
                    best_line = Some((dist, line.id));
                }
            }
        }
    }
    if let Some((_, id)) = best_line {
        return Some(id);
    }

    // 3. Areas (projected 2D polygon hit test)
    for area in overlay.areas.iter().rev() {
        if area.ring.len() < 3 {
            continue;
        }
        let projected: Option<Vec<(f64, f64)>> = area
            .ring
            .iter()
            .map(|p| {
                let y = resolve_y(p.y, p.x, p.z, area.snap_when_zero, 0.8, heights);
                camera
                    .project(Vec3::new(p.x, y, p.z))
                    .map(|(x, y, _)| (x, y))
            })
            .collect();
        if let Some(ring_2d) = projected
            && point_in_polygon_2d((sx, sy), &ring_2d)
        {
            return Some(area.id);
        }
    }

    None
}
