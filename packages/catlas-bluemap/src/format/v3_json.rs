use super::{DecodedHiresMesh, FormatError, HIRES_VERTEX_FLOATS, MaterialAtlasEntry, TextureAtlas};
use crate::config::HiresSettings;
use base64::Engine as _;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawTextureEntry {
    #[serde(default)]
    color: [f32; 4],
    #[serde(default)]
    half_transparent: bool,
    #[serde(default)]
    texture: String,
}

struct DecodedImage {
    index: usize,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    half_transparent: bool,
    color: [f32; 4],
}

fn decode_png_rgba(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), FormatError> {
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
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for chunk in buf.as_chunks::<3>().0 {
                out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for chunk in buf.as_chunks::<2>().0 {
                out.extend_from_slice(&[chunk[0], chunk[0], chunk[0], chunk[1]]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for &g in &buf {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        other => {
            return Err(FormatError::Png(format!(
                "unsupported PNG color type {other:?}"
            )));
        }
    };
    Ok((info.width, info.height, rgba))
}

fn solid_pixel(color: [f32; 4]) -> (u32, u32, Vec<u8>) {
    let to_u8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    (
        1,
        1,
        vec![
            to_u8(color[0]),
            to_u8(color[1]),
            to_u8(color[2]),
            to_u8(color[3]),
        ],
    )
}

/// Decodes BlueMap `textures.json` and shelf-packs all block textures into one RGBA8 atlas.
pub fn decode_textures_json(bytes: &[u8]) -> Result<TextureAtlas, FormatError> {
    let entries: Vec<RawTextureEntry> = serde_json::from_slice(bytes)?;
    let mut images = Vec::with_capacity(entries.len());
    for (index, entry) in entries.into_iter().enumerate() {
        let (width, height, rgba) = if let Some((_, b64)) = entry.texture.split_once(',') {
            match base64::engine::general_purpose::STANDARD.decode(b64.trim()) {
                Ok(raw) => decode_png_rgba(&raw).unwrap_or_else(|_| solid_pixel(entry.color)),
                Err(_) => solid_pixel(entry.color),
            }
        } else {
            solid_pixel(entry.color)
        };
        images.push(DecodedImage {
            index,
            width: width.max(1),
            height: height.max(1),
            rgba,
            half_transparent: entry.half_transparent,
            color: entry.color,
        });
    }

    // Sort tallest first for tight shelf packing.
    images.sort_by(|a, b| {
        b.height
            .cmp(&a.height)
            .then_with(|| b.width.cmp(&a.width))
            .then_with(|| a.index.cmp(&b.index))
    });

    let mut atlas_dim = 1024u32;
    let placements = loop {
        if let Some(placed) = try_shelf_pack(&images, atlas_dim) {
            break placed;
        }
        atlas_dim *= 2;
        if atlas_dim > 4096 {
            return Err(FormatError::InvalidData(
                "textures.json exceeds 4096x4096 atlas capacity".into(),
            ));
        }
    };

    let mut pixels = vec![0u8; (atlas_dim * atlas_dim * 4) as usize];
    let mut materials = vec![
        MaterialAtlasEntry {
            uv_rect: [0.0, 0.0, 0.0, 0.0],
            half_transparent: false,
            fallback_color: [1.0, 1.0, 1.0, 1.0],
        };
        images.len()
    ];

    let inv = 1.0 / atlas_dim as f32;
    for (img, (px, py)) in images.iter().zip(placements.iter().copied()) {
        for row in 0..img.height {
            let src_start = (row * img.width * 4) as usize;
            let src_end = src_start + (img.width * 4) as usize;
            let dst_start = (((py + row) * atlas_dim + px) * 4) as usize;
            let dst_end = dst_start + (img.width * 4) as usize;
            if src_end <= img.rgba.len() && dst_end <= pixels.len() {
                pixels[dst_start..dst_end].copy_from_slice(&img.rgba[src_start..src_end]);
            }
        }
        materials[img.index] = MaterialAtlasEntry {
            uv_rect: [
                px as f32 * inv,
                py as f32 * inv,
                img.width as f32 * inv,
                img.height as f32 * inv,
            ],
            half_transparent: img.half_transparent,
            fallback_color: img.color,
        };
    }

    Ok(TextureAtlas {
        width: atlas_dim,
        height: atlas_dim,
        pixels,
        materials,
    })
}

fn try_shelf_pack(images: &[DecodedImage], dim: u32) -> Option<Vec<(u32, u32)>> {
    let mut placements = Vec::with_capacity(images.len());
    let mut cursor_x = 0u32;
    let mut cursor_y = 0u32;
    let mut shelf_h = 0u32;

    for img in images {
        if img.width > dim || img.height > dim {
            return None;
        }
        if cursor_x + img.width > dim {
            cursor_x = 0;
            cursor_y += shelf_h;
            shelf_h = 0;
        }
        if cursor_y + img.height > dim {
            return None;
        }
        placements.push((cursor_x, cursor_y));
        cursor_x += img.width;
        shelf_h = shelf_h.max(img.height);
    }
    Some(placements)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawHiresRoot {
    tile_geometry: Option<RawBufferGeometry>,
    #[serde(default)]
    data: Option<RawGeometryData>,
}

#[derive(Deserialize)]
struct RawBufferGeometry {
    data: RawGeometryData,
}

#[derive(Deserialize)]
struct RawGeometryData {
    attributes: RawAttributes,
    #[serde(default)]
    groups: Vec<RawGroup>,
}

#[derive(Deserialize)]
struct RawAttributes {
    position: RawFloatArray,
    #[serde(default)]
    normal: Option<RawFloatArray>,
    #[serde(default)]
    color: Option<RawFloatArray>,
    #[serde(default)]
    uv: Option<RawFloatArray>,
    #[serde(default)]
    ao: Option<RawFloatArray>,
    #[serde(default)]
    blocklight: Option<RawFloatArray>,
    #[serde(default)]
    sunlight: Option<RawFloatArray>,
}

#[derive(Deserialize)]
struct RawFloatArray {
    array: Vec<f32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawGroup {
    material_index: usize,
    start: usize,
    count: usize,
}

/// Decodes a BlueMap v3 Three.js `BufferGeometry` hires JSON tile into GPU-ready vertex buffers.
pub fn decode_hires_v3_json(
    bytes: &[u8],
    tile_x: i32,
    tile_z: i32,
    settings: &HiresSettings,
    atlas: &TextureAtlas,
) -> Result<DecodedHiresMesh, FormatError> {
    let root: RawHiresRoot = serde_json::from_slice(bytes)?;
    let data = root
        .tile_geometry
        .map(|g| g.data)
        .or(root.data)
        .ok_or_else(|| FormatError::InvalidData("missing tileGeometry.data".into()))?;

    let pos = &data.attributes.position.array;
    if pos.len() % 3 != 0 {
        return Err(FormatError::InvalidData(
            "position attribute length is not divisible by 3".into(),
        ));
    }
    let vertex_count = pos.len() / 3;
    let normal = data.attributes.normal.as_ref().map(|a| a.array.as_slice());
    let color = data.attributes.color.as_ref().map(|a| a.array.as_slice());
    let uv = data.attributes.uv.as_ref().map(|a| a.array.as_slice());
    let ao = data.attributes.ao.as_ref().map(|a| a.array.as_slice());
    let blocklight = data
        .attributes
        .blocklight
        .as_ref()
        .map(|a| a.array.as_slice());
    let sunlight = data
        .attributes
        .sunlight
        .as_ref()
        .map(|a| a.array.as_slice());

    let scale_x = settings.scale[0] as f32;
    let scale_z = settings.scale[1] as f32;
    let span_x = settings.tile_size[0] as f64 * settings.scale[0];
    let span_z = settings.tile_size[1] as f64 * settings.scale[1];
    let origin_x = tile_x as f64 * span_x + settings.translate[0];
    let origin_z = tile_z as f64 * span_z + settings.translate[1];

    let mut opaque = Vec::with_capacity(vertex_count * HIRES_VERTEX_FLOATS);
    let mut transparent = Vec::new();
    let mut y_sum = 0.0f64;
    let mut y_samples = 0usize;

    let push_range = |start: usize,
                      count: usize,
                      mat: MaterialAtlasEntry,
                      target: &mut Vec<f32>,
                      y_sum: &mut f64,
                      y_samples: &mut usize| {
        let end = start.saturating_add(count).min(vertex_count);
        for v in start..end {
            let p3 = v * 3;
            let p2 = v * 2;
            let px = pos[p3] * scale_x;
            let py = pos[p3 + 1];
            let pz = pos[p3 + 2] * scale_z;
            *y_sum += py as f64;
            *y_samples += 1;

            let (nx, ny, nz) = normal
                .and_then(|n| (p3 + 2 < n.len()).then_some((n[p3], n[p3 + 1], n[p3 + 2])))
                .unwrap_or((0.0, 1.0, 0.0));
            let (cr, cg, cb) = color
                .and_then(|c| (p3 + 2 < c.len()).then_some((c[p3], c[p3 + 1], c[p3 + 2])))
                .unwrap_or((1.0, 1.0, 1.0));
            let (u, tv) = uv
                .and_then(|t| (p2 + 1 < t.len()).then_some((t[p2], t[p2 + 1])))
                .unwrap_or((0.0, 0.0));
            let a = ao.and_then(|arr| arr.get(v).copied()).unwrap_or(1.0);
            let bl = blocklight
                .and_then(|arr| arr.get(v).copied())
                .unwrap_or(0.0)
                / 15.0;
            let sl = sunlight.and_then(|arr| arr.get(v).copied()).unwrap_or(15.0) / 15.0;

            target.extend_from_slice(&[
                px,
                py,
                pz,
                nx,
                ny,
                nz,
                cr,
                cg,
                cb,
                u,
                tv,
                mat.uv_rect[0],
                mat.uv_rect[1],
                mat.uv_rect[2],
                mat.uv_rect[3],
                a,
                bl,
                sl,
            ]);
        }
    };

    if data.groups.is_empty() && vertex_count > 0 {
        let mat = atlas.material(0);
        let target = if mat.half_transparent {
            &mut transparent
        } else {
            &mut opaque
        };
        push_range(0, vertex_count, mat, target, &mut y_sum, &mut y_samples);
    } else {
        for group in &data.groups {
            let mat = atlas.material(group.material_index);
            let target = if mat.half_transparent {
                &mut transparent
            } else {
                &mut opaque
            };
            push_range(
                group.start,
                group.count,
                mat,
                target,
                &mut y_sum,
                &mut y_samples,
            );
        }
    }

    Ok(DecodedHiresMesh {
        tile_x,
        tile_z,
        origin_x,
        origin_z,
        span_x,
        span_z,
        opaque,
        transparent,
        average_y: (y_samples > 0).then(|| y_sum / y_samples as f64),
    })
}
