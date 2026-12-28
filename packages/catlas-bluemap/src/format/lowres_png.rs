use super::{DecodedLowresTile, FormatError, HeightGrid, LOWRES_VERTEX_FLOATS};
use crate::config::LowresSettings;
use crate::math::Vec3;

/// Decodes a BlueMap lowres PNG tile (`(tileSize.x + 1) x ((tileSize.y + 1) * 2)` RGBA8).
///
/// Top half stores surface color `(R, G, B, A)` where `A == 0` marks unrendered cells.
/// Bottom half stores `R = blocklight (0..15)` and `(G, B) = signed 16-bit big-endian height`.
pub fn decode_lowres_png(
    bytes: &[u8],
    lod: u8,
    tile_x: i32,
    tile_z: i32,
    settings: &LowresSettings,
) -> Result<DecodedLowresTile, FormatError> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder
        .read_info()
        .map_err(|e| FormatError::Png(e.to_string()))?;
    let mut buf = vec![0; reader.output_buffer_size().unwrap_or(0)];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| FormatError::Png(e.to_string()))?;
    buf.truncate(info.buffer_size());

    if info.color_type != png::ColorType::Rgba {
        return Err(FormatError::Png(format!(
            "expected RGBA lowres PNG, got {:?}",
            info.color_type
        )));
    }
    let w = info.width as usize;
    let full_h = info.height as usize;
    if w < 2 || full_h < 4 || !full_h.is_multiple_of(2) {
        return Err(FormatError::InvalidData(format!(
            "unexpected lowres PNG dimensions {w}x{full_h}"
        )));
    }
    let d = full_h / 2;

    let factor = settings.lod_factor.max(1) as f64;
    let cell_size = factor.powi(lod.saturating_sub(1) as i32);
    let span_x = settings.tile_size[0] as f64 * cell_size;
    let span_z = settings.tile_size[1] as f64 * cell_size;
    let origin_x = tile_x as f64 * span_x;
    let origin_z = tile_z as f64 * span_z;

    let mut heights = vec![None; w * d];
    let mut colors = vec![[0.0f32; 4]; w * d];
    let mut blocklights = vec![0.0f32; w * d];

    for z in 0..d {
        for x in 0..w {
            let idx = z * w + x;
            let top = idx * 4;
            let bot = ((z + d) * w + x) * 4;
            let a = buf[top + 3];
            if a == 0 {
                continue;
            }
            let r = buf[top] as f32 / 255.0;
            let g = buf[top + 1] as f32 / 255.0;
            let b = buf[top + 2] as f32 / 255.0;
            let alpha = a as f32 / 255.0;
            colors[idx] = [r, g, b, alpha];

            let bl = (buf[bot] as f32 / 15.0).clamp(0.0, 1.0);
            let h_i16 = i16::from_be_bytes([buf[bot + 1], buf[bot + 2]]);
            blocklights[idx] = bl;
            // Top face of block at integer height `h_i16` sits at `h_i16 + 1.0`.
            heights[idx] = Some(h_i16 as f32 + 1.0);
        }
    }

    // Keep full-resolution height grid for accurate height sampling, while striding huge 500x500
    // grids by 2 to keep Wasm mesh generation & GPU uploads fast.
    let step = if w > 256 && d > 256 { 2usize } else { 1usize };
    let cells_x = (w - 1) / step;
    let cells_z = (d - 1) / step;
    let mut vertices = Vec::with_capacity(cells_x * cells_z * 6 * LOWRES_VERTEX_FLOATS);
    let cell_f = cell_size as f32;

    let pos_at = |x: usize, z: usize| -> Option<Vec3> {
        let h = heights[z * w + x]?;
        Some(Vec3::new(
            x as f64 * cell_size,
            h as f64,
            z as f64 * cell_size,
        ))
    };

    for cz in 0..cells_z {
        let z0 = cz * step;
        let z1 = (z0 + step).min(d - 1);
        for cx in 0..cells_x {
            let x0 = cx * step;
            let x1 = (x0 + step).min(w - 1);

            let (Some(p00), Some(p10), Some(p01), Some(p11)) = (
                pos_at(x0, z0),
                pos_at(x1, z0),
                pos_at(x0, z1),
                pos_at(x1, z1),
            ) else {
                continue;
            };

            let c00 = colors[z0 * w + x0];
            let c10 = colors[z0 * w + x1];
            let c01 = colors[z1 * w + x0];
            let c11 = colors[z1 * w + x1];
            let l00 = blocklights[z0 * w + x0];
            let l10 = blocklights[z0 * w + x1];
            let l01 = blocklights[z1 * w + x0];
            let l11 = blocklights[z1 * w + x1];

            // Triangle 1: (p00, p01, p10) — upward-facing CCW in right-handed +X right, +Y up, +Z down
            let n1 = (p01 - p00).cross(p10 - p00).normalize();
            let n1 = if n1.length_sq() < 1e-6 { Vec3::UP } else { n1 };
            // Triangle 2: (p10, p01, p11)
            let n2 = (p01 - p10).cross(p11 - p10).normalize();
            let n2 = if n2.length_sq() < 1e-6 { Vec3::UP } else { n2 };

            let _ = cell_f;
            let mut push = |p: Vec3, n: Vec3, c: [f32; 4], bl: f32| {
                vertices.extend_from_slice(&[
                    p.x as f32, p.y as f32, p.z as f32, n.x as f32, n.y as f32, n.z as f32, c[0],
                    c[1], c[2], bl,
                ]);
            };

            push(p00, n1, c00, l00);
            push(p01, n1, c01, l01);
            push(p10, n1, c10, l10);

            push(p10, n2, c10, l10);
            push(p01, n2, c01, l01);
            push(p11, n2, c11, l11);
        }
    }

    Ok(DecodedLowresTile {
        lod,
        tile_x,
        tile_z,
        origin_x,
        origin_z,
        span_x,
        span_z,
        vertices,
        height_grid: HeightGrid {
            width: w,
            depth: d,
            origin_x,
            origin_z,
            cell_size,
            heights,
        },
    })
}
