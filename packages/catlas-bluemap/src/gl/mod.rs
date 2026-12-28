mod shaders;

use crate::camera::BlueMapCamera;
use crate::config::{MapSettings, TileCoord};
use crate::format::{
    DecodedHiresMesh, DecodedLowresTile, HIRES_VERTEX_FLOATS, LOWRES_VERTEX_FLOATS, TextureAtlas,
};
use crate::math::{PickMesh, Ray, Vec3};
use crate::scene::{BlueMapOverlay, HeightLookup, OVERLAY_VERTEX_FLOATS, build_overlay_meshes};
use crate::tiles::{HIRES_TILE_CAPACITY, TilePlan};
use lru::LruCache;
use std::num::NonZeroUsize;
use wasm_bindgen::JsCast;
use web_sys::{
    HtmlCanvasElement, WebGl2RenderingContext as Gl, WebGlBuffer, WebGlProgram, WebGlShader,
    WebGlTexture, WebGlUniformLocation, WebGlVertexArrayObject,
};

const HIRES_MASK_DIM: i32 = 32;

struct HiresGpuTile {
    pick: PickMesh,
    origin_x: f64,
    origin_z: f64,
    opaque_vao: Option<WebGlVertexArrayObject>,
    opaque_vbo: Option<WebGlBuffer>,
    opaque_count: i32,
    transparent_vao: Option<WebGlVertexArrayObject>,
    transparent_vbo: Option<WebGlBuffer>,
    transparent_count: i32,
}

impl HiresGpuTile {
    fn destroy(self, gl: &Gl) {
        if let Some(vao) = self.opaque_vao {
            gl.delete_vertex_array(Some(&vao));
        }
        if let Some(vbo) = self.opaque_vbo {
            gl.delete_buffer(Some(&vbo));
        }
        if let Some(vao) = self.transparent_vao {
            gl.delete_vertex_array(Some(&vao));
        }
        if let Some(vbo) = self.transparent_vbo {
            gl.delete_buffer(Some(&vbo));
        }
    }
}

struct LowresGpuTile {
    pick: PickMesh,
    origin_x: f64,
    origin_z: f64,
    vao: WebGlVertexArrayObject,
    vbo: WebGlBuffer,
    count: i32,
}

impl LowresGpuTile {
    fn destroy(self, gl: &Gl) {
        gl.delete_vertex_array(Some(&self.vao));
        gl.delete_buffer(Some(&self.vbo));
    }
}

struct HiresProgram {
    u_block: Option<WebGlUniformLocation>,
    program: WebGlProgram,
    u_vp: Option<WebGlUniformLocation>,
    u_origin: Option<WebGlUniformLocation>,
    u_atlas: Option<WebGlUniformLocation>,
    u_sky_color: Option<WebGlUniformLocation>,
    u_ambient: Option<WebGlUniformLocation>,
    u_fog_start: Option<WebGlUniformLocation>,
    u_fog_end: Option<WebGlUniformLocation>,
    u_grid: Option<WebGlUniformLocation>,
    u_alpha_test: Option<WebGlUniformLocation>,
}

struct LowresProgram {
    u_block: Option<WebGlUniformLocation>,
    program: WebGlProgram,
    u_vp: Option<WebGlUniformLocation>,
    u_origin: Option<WebGlUniformLocation>,
    u_world_origin_xz: Option<WebGlUniformLocation>,
    u_sky_color: Option<WebGlUniformLocation>,
    u_ambient: Option<WebGlUniformLocation>,
    u_fog_start: Option<WebGlUniformLocation>,
    u_fog_end: Option<WebGlUniformLocation>,
    u_grid: Option<WebGlUniformLocation>,
    u_hires_mask: Option<WebGlUniformLocation>,
    u_hires_mask_origin_xz: Option<WebGlUniformLocation>,
    u_hires_tile_span: Option<WebGlUniformLocation>,
    u_hires_mask_dim: Option<WebGlUniformLocation>,
    u_has_hires: Option<WebGlUniformLocation>,
}

struct OverlayProgram {
    program: WebGlProgram,
    u_vp: Option<WebGlUniformLocation>,
}

pub struct WebGl2Renderer {
    canvas: HtmlCanvasElement,
    gl: Gl,
    hires_prog: HiresProgram,
    lowres_prog: LowresProgram,
    overlay_prog: OverlayProgram,
    atlas_tex: Option<WebGlTexture>,
    hires_mask_tex: WebGlTexture,
    overlay_tri_vao: WebGlVertexArrayObject,
    overlay_tri_vbo: WebGlBuffer,
    overlay_line_vao: WebGlVertexArrayObject,
    overlay_line_vbo: WebGlBuffer,
    hires_tiles: LruCache<(i32, i32), HiresGpuTile>,
    lowres_tiles: LruCache<TileCoord, LowresGpuTile>,
    pub highlight: Option<Vec3>,
    last_rect: Option<[f64; 5]>,
    visible: bool,
}

fn compile_shader(gl: &Gl, kind: u32, src: &str) -> Result<WebGlShader, String> {
    let shader = gl
        .create_shader(kind)
        .ok_or_else(|| "Failed to create WebGL2 shader".to_owned())?;
    gl.shader_source(&shader, src);
    gl.compile_shader(&shader);
    if gl
        .get_shader_parameter(&shader, Gl::COMPILE_STATUS)
        .as_bool()
        .unwrap_or(false)
    {
        Ok(shader)
    } else {
        let log = gl.get_shader_info_log(&shader).unwrap_or_default();
        gl.delete_shader(Some(&shader));
        Err(format!("Shader compile error: {log}"))
    }
}

fn link_program(gl: &Gl, vert_src: &str, frag_src: &str) -> Result<WebGlProgram, String> {
    let vert = compile_shader(gl, Gl::VERTEX_SHADER, vert_src)?;
    let frag = compile_shader(gl, Gl::FRAGMENT_SHADER, frag_src)?;
    let program = gl
        .create_program()
        .ok_or_else(|| "Failed to create WebGL2 program".to_owned())?;
    gl.attach_shader(&program, &vert);
    gl.attach_shader(&program, &frag);
    gl.link_program(&program);
    gl.delete_shader(Some(&vert));
    gl.delete_shader(Some(&frag));
    if gl
        .get_program_parameter(&program, Gl::LINK_STATUS)
        .as_bool()
        .unwrap_or(false)
    {
        Ok(program)
    } else {
        let log = gl.get_program_info_log(&program).unwrap_or_default();
        gl.delete_program(Some(&program));
        Err(format!("Program link error: {log}"))
    }
}

fn upload_f32_buffer(gl: &Gl, vbo: &WebGlBuffer, data: &[f32], usage: u32) {
    gl.bind_buffer(Gl::ARRAY_BUFFER, Some(vbo));
    // Safety: `view` borrows `data` synchronously for the duration of `buffer_data_with_array_buffer_view`.
    unsafe {
        let view = js_sys::Float32Array::view(data);
        gl.buffer_data_with_array_buffer_view(Gl::ARRAY_BUFFER, &view, usage);
    }
}

fn setup_hires_vao(
    gl: &Gl,
    data: &[f32],
) -> Result<Option<(WebGlVertexArrayObject, WebGlBuffer, i32)>, String> {
    let count = (data.len() / HIRES_VERTEX_FLOATS) as i32;
    if count == 0 {
        return Ok(None);
    }
    let vao = gl
        .create_vertex_array()
        .ok_or_else(|| "Failed to create hires VAO".to_owned())?;
    let vbo = gl
        .create_buffer()
        .ok_or_else(|| "Failed to create hires VBO".to_owned())?;
    gl.bind_vertex_array(Some(&vao));
    upload_f32_buffer(gl, &vbo, data, Gl::STATIC_DRAW);

    let stride = (HIRES_VERTEX_FLOATS * 4) as i32;
    let attrs: [(u32, i32, i32); 6] = [
        (0, 3, 0),
        (1, 3, 3 * 4),
        (2, 3, 6 * 4),
        (3, 2, 9 * 4),
        (4, 4, 11 * 4),
        (5, 3, 15 * 4),
    ];
    for (loc, size, offset) in attrs {
        gl.enable_vertex_attrib_array(loc);
        gl.vertex_attrib_pointer_with_i32(loc, size, Gl::FLOAT, false, stride, offset);
    }
    gl.bind_vertex_array(None);
    Ok(Some((vao, vbo, count)))
}

fn setup_overlay_vao(gl: &Gl) -> Result<(WebGlVertexArrayObject, WebGlBuffer), String> {
    let vao = gl
        .create_vertex_array()
        .ok_or_else(|| "Failed to create overlay VAO".to_owned())?;
    let vbo = gl
        .create_buffer()
        .ok_or_else(|| "Failed to create overlay VBO".to_owned())?;
    gl.bind_vertex_array(Some(&vao));
    gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&vbo));
    let stride = (OVERLAY_VERTEX_FLOATS * 4) as i32;
    gl.enable_vertex_attrib_array(0);
    gl.vertex_attrib_pointer_with_i32(0, 3, Gl::FLOAT, false, stride, 0);
    gl.enable_vertex_attrib_array(1);
    gl.vertex_attrib_pointer_with_i32(1, 4, Gl::FLOAT, false, stride, 3 * 4);
    gl.bind_vertex_array(None);
    Ok((vao, vbo))
}

impl WebGl2Renderer {
    pub fn new() -> Result<Self, String> {
        let window = web_sys::window().ok_or_else(|| "Missing window".to_owned())?;
        let document = window
            .document()
            .ok_or_else(|| "Missing document".to_owned())?;
        let body = document.body().ok_or_else(|| "Missing body".to_owned())?;

        // Ensure GPUI's canvas sits above the BlueMap WebGL2 canvas so transparent GPUI overlays composite on top.
        if let Ok(Some(gpui_canvas)) = document.query_selector("canvas")
            && let Ok(el) = gpui_canvas.dyn_into::<web_sys::HtmlElement>()
        {
            let style = el.style();
            let _ = style.set_property("position", "relative");
            let _ = style.set_property("z-index", "1");
        }

        let canvas: HtmlCanvasElement = document
            .create_element("canvas")
            .map_err(|_| "Failed to create bluemap canvas".to_owned())?
            .dyn_into()
            .map_err(|_| "Element is not HtmlCanvasElement".to_owned())?;
        canvas.set_id("catlas-bluemap-canvas");
        let style = canvas.style();
        for (k, v) in [
            ("position", "fixed"),
            ("left", "0px"),
            ("top", "0px"),
            ("width", "0px"),
            ("height", "0px"),
            ("z-index", "0"),
            ("pointer-events", "none"),
            ("display", "none"),
        ] {
            let _ = style.set_property(k, v);
        }
        let first_child = body.first_child();
        let _ = body.insert_before(&canvas, first_child.as_ref());

        let opts = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&opts, &"antialias".into(), &true.into());
        let _ = js_sys::Reflect::set(&opts, &"alpha".into(), &false.into());
        let _ = js_sys::Reflect::set(&opts, &"depth".into(), &true.into());
        let _ = js_sys::Reflect::set(&opts, &"powerPreference".into(), &"high-performance".into());

        let gl: Gl = canvas
            .get_context_with_context_options("webgl2", &opts)
            .map_err(|_| "WebGL2 context request failed".to_owned())?
            .ok_or_else(|| "WebGL2 is not supported in this browser".to_owned())?
            .dyn_into()
            .map_err(|_| "Context is not WebGl2RenderingContext".to_owned())?;

        let hp = link_program(&gl, shaders::HIRES_VERT, shaders::HIRES_FRAG)?;
        let hires_prog = HiresProgram {
            u_block: gl.get_uniform_location(&hp, "u_block"),
            u_vp: gl.get_uniform_location(&hp, "u_vp"),
            u_origin: gl.get_uniform_location(&hp, "u_origin"),
            u_atlas: gl.get_uniform_location(&hp, "u_atlas"),
            u_sky_color: gl.get_uniform_location(&hp, "u_sky_color"),
            u_ambient: gl.get_uniform_location(&hp, "u_ambient"),
            u_fog_start: gl.get_uniform_location(&hp, "u_fog_start"),
            u_fog_end: gl.get_uniform_location(&hp, "u_fog_end"),
            u_grid: gl.get_uniform_location(&hp, "u_grid"),
            u_alpha_test: gl.get_uniform_location(&hp, "u_alpha_test"),
            program: hp,
        };

        let lp = link_program(&gl, shaders::LOWRES_VERT, shaders::LOWRES_FRAG)?;
        let lowres_prog = LowresProgram {
            u_block: gl.get_uniform_location(&lp, "u_block"),
            u_vp: gl.get_uniform_location(&lp, "u_vp"),
            u_origin: gl.get_uniform_location(&lp, "u_origin"),
            u_world_origin_xz: gl.get_uniform_location(&lp, "u_world_origin_xz"),
            u_sky_color: gl.get_uniform_location(&lp, "u_sky_color"),
            u_ambient: gl.get_uniform_location(&lp, "u_ambient"),
            u_fog_start: gl.get_uniform_location(&lp, "u_fog_start"),
            u_fog_end: gl.get_uniform_location(&lp, "u_fog_end"),
            u_grid: gl.get_uniform_location(&lp, "u_grid"),
            u_hires_mask: gl.get_uniform_location(&lp, "u_hires_mask"),
            u_hires_mask_origin_xz: gl.get_uniform_location(&lp, "u_hires_mask_origin_xz"),
            u_hires_tile_span: gl.get_uniform_location(&lp, "u_hires_tile_span"),
            u_hires_mask_dim: gl.get_uniform_location(&lp, "u_hires_mask_dim"),
            u_has_hires: gl.get_uniform_location(&lp, "u_has_hires"),
            program: lp,
        };

        let op = link_program(&gl, shaders::OVERLAY_VERT, shaders::OVERLAY_FRAG)?;
        let overlay_prog = OverlayProgram {
            u_vp: gl.get_uniform_location(&op, "u_vp"),
            program: op,
        };

        let hires_mask_tex = gl
            .create_texture()
            .ok_or_else(|| "Failed to create hires mask texture".to_owned())?;
        gl.bind_texture(Gl::TEXTURE_2D, Some(&hires_mask_tex));
        gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_MIN_FILTER, Gl::NEAREST as i32);
        gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_MAG_FILTER, Gl::NEAREST as i32);
        gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_WRAP_S, Gl::CLAMP_TO_EDGE as i32);
        gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_WRAP_T, Gl::CLAMP_TO_EDGE as i32);
        let zeros = vec![0u8; (HIRES_MASK_DIM * HIRES_MASK_DIM) as usize];
        let _ = gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
            Gl::TEXTURE_2D,
            0,
            Gl::R8 as i32,
            HIRES_MASK_DIM,
            HIRES_MASK_DIM,
            0,
            Gl::RED,
            Gl::UNSIGNED_BYTE,
            Some(&zeros),
        );

        let (overlay_tri_vao, overlay_tri_vbo) = setup_overlay_vao(&gl)?;
        let (overlay_line_vao, overlay_line_vbo) = setup_overlay_vao(&gl)?;

        Ok(Self {
            canvas,
            gl,
            hires_prog,
            lowres_prog,
            overlay_prog,
            atlas_tex: None,
            hires_mask_tex,
            overlay_tri_vao,
            overlay_tri_vbo,
            overlay_line_vao,
            overlay_line_vbo,
            hires_tiles: LruCache::new(NonZeroUsize::new(HIRES_TILE_CAPACITY).unwrap()),
            lowres_tiles: LruCache::new(NonZeroUsize::new(48).unwrap()),
            last_rect: None,
            highlight: None,
            visible: false,
        })
    }

    pub fn set_visible(&mut self, visible: bool) {
        if self.visible != visible {
            self.visible = visible;
            let _ = self
                .canvas
                .style()
                .set_property("display", if visible { "block" } else { "none" });
        }
    }

    pub fn sync_viewport(&mut self, left: f64, top: f64, width: f64, height: f64, dpr: f64) {
        let key = [left, top, width, height, dpr];
        if self.last_rect == Some(key) {
            return;
        }
        self.last_rect = Some(key);
        let style = self.canvas.style();
        let _ = style.set_property("left", &format!("{left:.2}px"));
        let _ = style.set_property("top", &format!("{top:.2}px"));
        let _ = style.set_property("width", &format!("{width:.2}px"));
        let _ = style.set_property("height", &format!("{height:.2}px"));
        let pw = (width * dpr).round().max(1.0) as u32;
        let ph = (height * dpr).round().max(1.0) as u32;
        if self.canvas.width() != pw {
            self.canvas.set_width(pw);
        }
        if self.canvas.height() != ph {
            self.canvas.set_height(ph);
        }
    }

    pub fn upload_atlas(&mut self, atlas: &TextureAtlas) -> Result<(), String> {
        if let Some(old) = self.atlas_tex.take() {
            self.gl.delete_texture(Some(&old));
        }
        let tex = self
            .gl
            .create_texture()
            .ok_or_else(|| "Failed to create atlas texture".to_owned())?;
        self.gl.bind_texture(Gl::TEXTURE_2D, Some(&tex));
        self.gl
            .tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_MIN_FILTER, Gl::NEAREST as i32);
        self.gl
            .tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_MAG_FILTER, Gl::NEAREST as i32);
        self.gl
            .tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_WRAP_S, Gl::CLAMP_TO_EDGE as i32);
        self.gl
            .tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_WRAP_T, Gl::CLAMP_TO_EDGE as i32);
        self.gl
            .tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
                Gl::TEXTURE_2D,
                0,
                Gl::RGBA as i32,
                atlas.width as i32,
                atlas.height as i32,
                0,
                Gl::RGBA,
                Gl::UNSIGNED_BYTE,
                Some(&atlas.pixels),
            )
            .map_err(|_| "Failed uploading texture atlas".to_owned())?;
        self.atlas_tex = Some(tex);
        Ok(())
    }

    pub fn clear_tiles(&mut self) {
        while let Some((_, tile)) = self.hires_tiles.pop_lru() {
            tile.destroy(&self.gl);
        }
        while let Some((_, tile)) = self.lowres_tiles.pop_lru() {
            tile.destroy(&self.gl);
        }
    }

    pub fn has_hires_tile(&self, key: &(i32, i32)) -> bool {
        self.hires_tiles.contains(key)
    }

    pub fn has_lowres_tile(&self, key: &TileCoord) -> bool {
        self.lowres_tiles.contains(key)
    }

    pub fn upload_hires_tile(&mut self, mesh: &DecodedHiresMesh) -> Result<(), String> {
        let opaque = setup_hires_vao(&self.gl, &mesh.opaque)?;
        let transparent = setup_hires_vao(&self.gl, &mesh.transparent)?;
        let (opaque_vao, opaque_vbo, opaque_count) = match opaque {
            Some((vao, vbo, count)) => (Some(vao), Some(vbo), count),
            None => (None, None, 0),
        };
        let (transparent_vao, transparent_vbo, transparent_count) = match transparent {
            Some((vao, vbo, count)) => (Some(vao), Some(vbo), count),
            None => (None, None, 0),
        };
        let gpu = HiresGpuTile {
            pick: PickMesh::new(&[&mesh.opaque, &mesh.transparent], HIRES_VERTEX_FLOATS),
            origin_x: mesh.origin_x,
            origin_z: mesh.origin_z,
            opaque_vao,
            opaque_vbo,
            opaque_count,
            transparent_vao,
            transparent_vbo,
            transparent_count,
        };
        if let Some((_, evicted)) = self.hires_tiles.push((mesh.tile_x, mesh.tile_z), gpu) {
            evicted.destroy(&self.gl);
        }
        Ok(())
    }

    pub fn upload_lowres_tile(&mut self, tile: &DecodedLowresTile) -> Result<(), String> {
        let count = tile.vertex_count() as i32;
        if count == 0 {
            return Ok(());
        }
        let vao = self
            .gl
            .create_vertex_array()
            .ok_or_else(|| "Failed to create lowres VAO".to_owned())?;
        let vbo = self
            .gl
            .create_buffer()
            .ok_or_else(|| "Failed to create lowres VBO".to_owned())?;
        self.gl.bind_vertex_array(Some(&vao));
        upload_f32_buffer(&self.gl, &vbo, &tile.vertices, Gl::STATIC_DRAW);

        let stride = (LOWRES_VERTEX_FLOATS * 4) as i32;
        for (loc, size, offset) in [(0, 3, 0), (1, 3, 3 * 4), (2, 3, 6 * 4), (3, 1, 9 * 4)] {
            self.gl.enable_vertex_attrib_array(loc);
            self.gl
                .vertex_attrib_pointer_with_i32(loc, size, Gl::FLOAT, false, stride, offset);
        }
        self.gl.bind_vertex_array(None);

        let gpu = LowresGpuTile {
            pick: PickMesh::new(&[&tile.vertices], LOWRES_VERTEX_FLOATS),
            origin_x: tile.origin_x,
            origin_z: tile.origin_z,
            vao,
            vbo,
            count,
        };
        let key = TileCoord::new(tile.lod, tile.tile_x, tile.tile_z);
        if let Some((_, evicted)) = self.lowres_tiles.push(key, gpu) {
            evicted.destroy(&self.gl);
        }
        Ok(())
    }

    pub fn pick(&self, ray: Ray, plan: &TilePlan, settings: &MapSettings) -> Option<Vec3> {
        let mut nearest = f64::INFINITY;
        let mut block = None;
        for key in &plan.hires {
            if let Some(tile) = self.hires_tiles.peek(key)
                && let Some((t, b)) = tile.pick.hit(
                    &ray,
                    Vec3::new(tile.origin_x, 0., tile.origin_z),
                    nearest,
                    |_| true,
                )
            {
                nearest = t;
                block = Some(b);
            }
        }
        for key in &plan.lowres {
            if let Some(tile) = self.lowres_tiles.peek(key)
                && let Some((t, b)) = tile.pick.hit(
                    &ray,
                    Vec3::new(tile.origin_x, 0., tile.origin_z),
                    nearest,
                    |p| {
                        let key = settings.world_to_hires_tile(p.x, p.z);
                        !(self.hires_tiles.contains(&key) && plan.hires.contains(&key))
                    },
                )
            {
                nearest = t;
                block = Some(b);
            }
        }
        block
    }

    pub fn render(
        &mut self,
        camera: &BlueMapCamera,
        settings: &MapSettings,
        plan: &TilePlan,
        tile_grid: bool,
        overlay: &BlueMapOverlay,
        heights: &dyn HeightLookup,
    ) {
        if !self.visible {
            return;
        }
        let gl = &self.gl;
        let w = self.canvas.width() as i32;
        let h = self.canvas.height() as i32;
        if w <= 0 || h <= 0 {
            return;
        }

        let highlight = self.highlight.map_or([0.; 4], |b| {
            let [x, y, z] = (b - camera.target).to_f32();
            [x, y, z, 1.]
        });
        // Pass the tile span and line width in physical pixels. Each pass uses one LOD.
        let set_grid = |uniform: &Option<WebGlUniformLocation>, (x, z): (f64, f64)| {
            let width = if tile_grid {
                (h as f64 / camera.size.1.max(1.0)) as f32
            } else {
                0.0
            };
            gl.uniform3f(uniform.as_ref(), x as f32, z as f32, width);
        };
        gl.viewport(0, 0, w, h);
        let sky = settings.sky_color;
        gl.clear_color(sky[0], sky[1], sky[2], 1.0);
        gl.enable(Gl::DEPTH_TEST);
        gl.depth_mask(true);
        gl.depth_func(Gl::LEQUAL);
        gl.disable(Gl::BLEND);
        gl.clear(Gl::COLOR_BUFFER_BIT | Gl::DEPTH_BUFFER_BIT);

        // Floating-origin camera matrix centered at `camera.target` for jitter-free coordinates.
        let vp_rel = BlueMapCamera {
            target: Vec3::ZERO,
            ..*camera
        }
        .view_projection_matrix()
        .to_f32();
        let fog_start = (camera.distance * 2.2).clamp(350.0, 2_500.0) as f32;
        let fog_end = (camera.distance * 6.5).clamp(1_200.0, 7_500.0) as f32;

        // Build 32x32 hires coverage mask around the camera's hires tile so lowres cells under
        // loaded hires tiles are discarded cleanly without z-fighting.
        let (center_hx, center_hz) = settings.world_to_hires_tile(camera.target.x, camera.target.z);
        let mask_min_x = center_hx - HIRES_MASK_DIM / 2;
        let mask_min_z = center_hz - HIRES_MASK_DIM / 2;
        let mut mask_bytes = [0u8; (HIRES_MASK_DIM * HIRES_MASK_DIM) as usize];
        let mut loaded_hires_any = false;
        // Refresh every resident tile, even when the fetch queue is full.
        // Visit nearest last so the center stays most recently used.
        for &(tx, tz) in plan.hires.iter().rev() {
            if self.hires_tiles.promote(&(tx, tz)) {
                loaded_hires_any = true;
                let mx = tx - mask_min_x;
                let mz = tz - mask_min_z;
                if (0..HIRES_MASK_DIM).contains(&mx) && (0..HIRES_MASK_DIM).contains(&mz) {
                    mask_bytes[(mz * HIRES_MASK_DIM + mx) as usize] = 255;
                }
            }
        }
        if loaded_hires_any {
            gl.active_texture(Gl::TEXTURE1);
            gl.bind_texture(Gl::TEXTURE_2D, Some(&self.hires_mask_tex));
            gl.pixel_storei(Gl::UNPACK_ALIGNMENT, 1);
            let _ = gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_u8_array(
                Gl::TEXTURE_2D,
                0,
                0,
                0,
                HIRES_MASK_DIM,
                HIRES_MASK_DIM,
                Gl::RED,
                Gl::UNSIGNED_BYTE,
                Some(&mask_bytes),
            );
        }

        // 1. Lowres terrain pass
        if let Some(first) = plan.lowres.first() {
            let (mask_ox, mask_oz) = settings.hires_world_origin(mask_min_x, mask_min_z);
            let (hspan_x, hspan_z) = settings.hires_tile_span();
            gl.use_program(Some(&self.lowres_prog.program));
            gl.uniform4fv_with_f32_array(self.lowres_prog.u_block.as_ref(), &highlight);
            set_grid(
                &self.lowres_prog.u_grid,
                settings.lowres_tile_span(first.lod),
            );
            gl.uniform_matrix4fv_with_f32_array(self.lowres_prog.u_vp.as_ref(), false, &vp_rel);
            gl.uniform3f(
                self.lowres_prog.u_sky_color.as_ref(),
                sky[0],
                sky[1],
                sky[2],
            );
            gl.uniform1f(self.lowres_prog.u_ambient.as_ref(), settings.ambient_light);
            gl.uniform1f(self.lowres_prog.u_fog_start.as_ref(), fog_start);
            gl.uniform1f(self.lowres_prog.u_fog_end.as_ref(), fog_end);
            gl.uniform1i(self.lowres_prog.u_hires_mask.as_ref(), 1);
            gl.uniform2f(
                self.lowres_prog.u_hires_mask_origin_xz.as_ref(),
                mask_ox as f32,
                mask_oz as f32,
            );
            gl.uniform2f(
                self.lowres_prog.u_hires_tile_span.as_ref(),
                hspan_x as f32,
                hspan_z as f32,
            );
            gl.uniform1f(
                self.lowres_prog.u_hires_mask_dim.as_ref(),
                HIRES_MASK_DIM as f32,
            );
            gl.uniform1f(
                self.lowres_prog.u_has_hires.as_ref(),
                if loaded_hires_any { 1.0 } else { 0.0 },
            );
            gl.enable(Gl::POLYGON_OFFSET_FILL);
            gl.polygon_offset(2.0, 4.0);
            for coord in &plan.lowres {
                if let Some(tile) = self.lowres_tiles.get(coord) {
                    gl.uniform3f(
                        self.lowres_prog.u_origin.as_ref(),
                        (tile.origin_x - camera.target.x) as f32,
                        -camera.target.y as f32,
                        (tile.origin_z - camera.target.z) as f32,
                    );
                    gl.uniform2f(
                        self.lowres_prog.u_world_origin_xz.as_ref(),
                        tile.origin_x as f32,
                        tile.origin_z as f32,
                    );
                    gl.bind_vertex_array(Some(&tile.vao));
                    gl.draw_arrays(Gl::TRIANGLES, 0, tile.count);
                }
            }
            gl.disable(Gl::POLYGON_OFFSET_FILL);
        }

        // 2. Hires opaque + alpha-cutout pass, then half-transparent pass
        if let Some(atlas_tex) = &self.atlas_tex
            && loaded_hires_any
        {
            gl.use_program(Some(&self.hires_prog.program));
            gl.uniform4fv_with_f32_array(self.hires_prog.u_block.as_ref(), &highlight);
            set_grid(&self.hires_prog.u_grid, settings.hires_tile_span());
            gl.active_texture(Gl::TEXTURE0);
            gl.bind_texture(Gl::TEXTURE_2D, Some(atlas_tex));
            gl.uniform1i(self.hires_prog.u_atlas.as_ref(), 0);
            gl.uniform_matrix4fv_with_f32_array(self.hires_prog.u_vp.as_ref(), false, &vp_rel);
            gl.uniform3f(self.hires_prog.u_sky_color.as_ref(), sky[0], sky[1], sky[2]);
            gl.uniform1f(self.hires_prog.u_ambient.as_ref(), settings.ambient_light);
            gl.uniform1f(self.hires_prog.u_fog_start.as_ref(), fog_start);
            gl.uniform1f(self.hires_prog.u_fog_end.as_ref(), fog_end);

            // Opaque / cutout
            gl.disable(Gl::BLEND);
            gl.depth_mask(true);
            gl.uniform1f(self.hires_prog.u_alpha_test.as_ref(), 1.0);
            for key in &plan.hires {
                if let Some(tile) = self.hires_tiles.peek(key)
                    && let Some(vao) = &tile.opaque_vao
                {
                    gl.uniform3f(
                        self.hires_prog.u_origin.as_ref(),
                        (tile.origin_x - camera.target.x) as f32,
                        -camera.target.y as f32,
                        (tile.origin_z - camera.target.z) as f32,
                    );
                    gl.bind_vertex_array(Some(vao));
                    gl.draw_arrays(Gl::TRIANGLES, 0, tile.opaque_count);
                }
            }

            // Translucent (water, glass, ice)
            gl.enable(Gl::BLEND);
            gl.blend_func(Gl::SRC_ALPHA, Gl::ONE_MINUS_SRC_ALPHA);
            gl.depth_mask(false);
            gl.uniform1f(self.hires_prog.u_alpha_test.as_ref(), 0.0);
            for key in &plan.hires {
                if let Some(tile) = self.hires_tiles.peek(key)
                    && let Some(vao) = &tile.transparent_vao
                {
                    gl.uniform3f(
                        self.hires_prog.u_origin.as_ref(),
                        (tile.origin_x - camera.target.x) as f32,
                        -camera.target.y as f32,
                        (tile.origin_z - camera.target.z) as f32,
                    );
                    gl.bind_vertex_array(Some(vao));
                    gl.draw_arrays(Gl::TRIANGLES, 0, tile.transparent_count);
                }
            }
            gl.depth_mask(true);
        }

        // 3. Catlas 3D geospatial overlay pass (areas, lines, marker stems)
        let meshes = build_overlay_meshes(overlay, camera.target, heights);
        if !meshes.triangles.is_empty() || !meshes.lines.is_empty() {
            gl.use_program(Some(&self.overlay_prog.program));
            gl.uniform_matrix4fv_with_f32_array(self.overlay_prog.u_vp.as_ref(), false, &vp_rel);
            gl.enable(Gl::BLEND);
            gl.blend_func(Gl::SRC_ALPHA, Gl::ONE_MINUS_SRC_ALPHA);
            gl.depth_mask(false);
            gl.enable(Gl::POLYGON_OFFSET_FILL);
            gl.polygon_offset(-2.0, -2.0);

            if !meshes.triangles.is_empty() {
                gl.bind_vertex_array(Some(&self.overlay_tri_vao));
                upload_f32_buffer(
                    gl,
                    &self.overlay_tri_vbo,
                    &meshes.triangles,
                    Gl::STREAM_DRAW,
                );
                gl.draw_arrays(
                    Gl::TRIANGLES,
                    0,
                    (meshes.triangles.len() / OVERLAY_VERTEX_FLOATS) as i32,
                );
            }
            if !meshes.lines.is_empty() {
                gl.bind_vertex_array(Some(&self.overlay_line_vao));
                upload_f32_buffer(gl, &self.overlay_line_vbo, &meshes.lines, Gl::STREAM_DRAW);
                gl.draw_arrays(
                    Gl::LINES,
                    0,
                    (meshes.lines.len() / OVERLAY_VERTEX_FLOATS) as i32,
                );
            }
            gl.disable(Gl::POLYGON_OFFSET_FILL);
            gl.depth_mask(true);
            gl.disable(Gl::BLEND);
        }

        gl.bind_vertex_array(None);
    }
}

impl Drop for WebGl2Renderer {
    fn drop(&mut self) {
        self.clear_tiles();
        if let Some(tex) = self.atlas_tex.take() {
            self.gl.delete_texture(Some(&tex));
        }
        self.gl.delete_texture(Some(&self.hires_mask_tex));
        self.gl.delete_vertex_array(Some(&self.overlay_tri_vao));
        self.gl.delete_buffer(Some(&self.overlay_tri_vbo));
        self.gl.delete_vertex_array(Some(&self.overlay_line_vao));
        self.gl.delete_buffer(Some(&self.overlay_line_vbo));
        self.gl.delete_program(Some(&self.hires_prog.program));
        self.gl.delete_program(Some(&self.lowres_prog.program));
        self.gl.delete_program(Some(&self.overlay_prog.program));
        self.canvas.remove();
    }
}
