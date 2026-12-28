// Use tile-local positions so translated tiles and large world coordinates stay aligned.
// Evaluate derivatives before either terrain shader discards masked fragments.
macro_rules! terrain_fragment {
    ($body:literal) => {
        concat!(
            r#"#version 300 es
precision highp float;

in vec2 v_tile_xz;
uniform vec3 u_grid;
uniform vec4 u_block;
in vec3 v_relative;

vec3 highlightBlock(vec3 color, vec3 normal) {
    if (u_block.w == 0.0) return color;
    vec3 local = v_relative - u_block.xyz - normal * 0.001;
    if (all(equal(floor(local), vec3(0.0)))) {
        return mix(color, vec3(1.0, 0.74, 0.06), 0.8);
    }
    return color;
}

float tileBoundary() {
    if (u_grid.z <= 0.0) return 0.0;
    vec2 edge = min(abs(v_tile_xz), abs(u_grid.xy - v_tile_xz));
    vec2 footprint = fwidth(v_tile_xz);
    vec2 pixels = edge / max(footprint, vec2(1e-6));
    // Interpolation on a wall exactly on the far edge can fluctuate by a few
    // float ULPs. Ignore that noise relative to the size of the tile.
    vec2 line = step(u_grid.xy * 1e-6, footprint) *
        (1.0 - smoothstep(vec2(0.0), vec2(1.5 * u_grid.z), pixels));
    return 0.9 * max(line.x, line.y);
}
"#,
            $body
        )
    };
}

pub const HIRES_VERT: &str = r#"#version 300 es
precision highp float;

layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec3 a_color;
layout(location = 3) in vec2 a_uv;
layout(location = 4) in vec4 a_uv_rect;
layout(location = 5) in vec3 a_light_ao;

uniform mat4 u_vp;
uniform vec3 u_origin;

out vec3 v_normal;
out vec3 v_color;
out vec2 v_uv;
out vec4 v_uv_rect;
out vec3 v_light_ao;
out float v_dist;
out vec2 v_tile_xz;
out vec3 v_relative;

void main() {
    vec3 rel_pos = a_pos + u_origin;
    gl_Position = u_vp * vec4(rel_pos, 1.0);
    v_normal = a_normal;
    v_color = a_color;
    v_uv = a_uv;
    v_uv_rect = a_uv_rect;
    v_light_ao = a_light_ao;
    v_dist = length(rel_pos);
    v_tile_xz = a_pos.xz;
    v_relative = rel_pos;
}
"#;

pub const HIRES_FRAG: &str = terrain_fragment!(
    r#"

in vec3 v_normal;
in vec3 v_color;
in vec2 v_uv;
in vec4 v_uv_rect;
in vec3 v_light_ao;
in float v_dist;

uniform sampler2D u_atlas;
uniform vec3 u_sky_color;
uniform float u_ambient;
uniform float u_fog_start;
uniform float u_fog_end;
uniform float u_alpha_test;

out vec4 o_color;

void main() {
    float grid = tileBoundary();
    // BlueMap v3 UVs and the uploaded PNG rows both start at the top.
    vec2 local_uv = clamp(fract(v_uv), vec2(0.002), vec2(0.998));
    vec2 atlas_uv = v_uv_rect.xy + local_uv * v_uv_rect.zw;
    vec4 tex = texture(u_atlas, atlas_uv);
    if (u_alpha_test > 0.5 && tex.a < 0.5) {
        discard;
    }

    vec3 n = normalize(v_normal);
    float dir = 0.68 + 0.32 * max(dot(n, normalize(vec3(0.35, 0.88, 0.28))), 0.0);
    float light = clamp(max(v_light_ao.z, v_light_ao.y) * 0.88 + max(u_ambient, 0.16), 0.20, 1.0);
    float ao = mix(0.48, 1.0, clamp(v_light_ao.x, 0.0, 1.0));
    vec3 shaded = tex.rgb * v_color * dir * light * ao;

    float fog = clamp((v_dist - u_fog_start) / max(u_fog_end - u_fog_start, 1.0), 0.0, 1.0);
    o_color = vec4(mix(mix(highlightBlock(shaded, n), vec3(0.16, 0.94, 1.0), grid), u_sky_color, fog * fog), tex.a);
}
"#
);

pub const LOWRES_VERT: &str = r#"#version 300 es
precision highp float;

layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec3 a_color;
layout(location = 3) in float a_blocklight;

uniform mat4 u_vp;
uniform vec3 u_origin;
uniform vec2 u_world_origin_xz;

out vec3 v_normal;
out vec3 v_color;
out float v_blocklight;
out float v_dist;
out vec2 v_tile_xz;
out vec3 v_relative;
out vec2 v_world_xz;

void main() {
    vec3 rel_pos = a_pos + u_origin;
    gl_Position = u_vp * vec4(rel_pos, 1.0);
    v_normal = a_normal;
    v_color = a_color;
    v_blocklight = a_blocklight;
    v_dist = length(rel_pos);
    v_tile_xz = a_pos.xz;
    v_relative = rel_pos;
    v_world_xz = a_pos.xz + u_world_origin_xz;
}
"#;

pub const LOWRES_FRAG: &str = terrain_fragment!(
    r#"

in vec3 v_normal;
in vec3 v_color;
in float v_blocklight;
in float v_dist;
in vec2 v_world_xz;

uniform vec3 u_sky_color;
uniform float u_ambient;
uniform float u_fog_start;
uniform float u_fog_end;
uniform sampler2D u_hires_mask;
uniform vec2 u_hires_mask_origin_xz;
uniform vec2 u_hires_tile_span;
uniform float u_hires_mask_dim;
uniform float u_has_hires;

out vec4 o_color;

void main() {
    float grid = tileBoundary();
    if (u_has_hires > 0.5) {
        vec2 cell = floor((v_world_xz - u_hires_mask_origin_xz) / u_hires_tile_span);
        if (cell.x >= 0.0 && cell.y >= 0.0 && cell.x < u_hires_mask_dim && cell.y < u_hires_mask_dim) {
            vec2 mask_uv = (cell + vec2(0.5)) / u_hires_mask_dim;
            if (texture(u_hires_mask, mask_uv).r > 0.5) {
                discard;
            }
        }
    }

    vec3 n = normalize(v_normal);
    float dir = 0.65 + 0.35 * max(dot(n, normalize(vec3(0.35, 0.88, 0.28))), 0.0);
    float light = clamp(max(0.88, v_blocklight) + u_ambient * 0.25, 0.25, 1.0);
    vec3 shaded = v_color * dir * light;

    float fog = clamp((v_dist - u_fog_start) / max(u_fog_end - u_fog_start, 1.0), 0.0, 1.0);
    o_color = vec4(mix(mix(highlightBlock(shaded, n), vec3(0.16, 0.94, 1.0), grid), u_sky_color, fog * fog), 1.0);
}
"#
);

pub const OVERLAY_VERT: &str = r#"#version 300 es
precision highp float;

layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec4 a_color;

uniform mat4 u_vp;

out vec4 v_color;

void main() {
    gl_Position = u_vp * vec4(a_pos, 1.0);
    v_color = a_color;
}
"#;

pub const OVERLAY_FRAG: &str = r#"#version 300 es
precision highp float;

in vec4 v_color;
out vec4 o_color;

void main() {
    o_color = v_color;
}
"#;
