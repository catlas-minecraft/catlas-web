use crate::camera::{BlueMapCamera, BlueMapProjection};
use crate::config::{BlueMapEndpoints, BlueMapSource, MapSettings, TileCoord};
use crate::format::{HeightGrid, TextureAtlas};
use crate::gl::WebGl2Renderer;
use crate::loader;
use crate::math::Vec3;
use crate::scene::{BlueMapOverlay, HeightLookup, hit_test, project_markers};
use crate::tiles::{RenderDistances, TilePlan, plan_visible_tiles};
use catlas_map::Camera as Camera2D;
use gpui::{
    BorderStyle, Bounds, ContentMask, Context, DispatchPhase, EventEmitter, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PinchEvent, Pixels, ScrollEvent, ScrollSource,
    SharedString, TextAlign, TextRun, TouchDragEvent, TouchPhase, Window, canvas, div, fill, point,
    prelude::*, px, quad, rgb, rgba, size,
};
use lru::LruCache;
use std::collections::HashSet;
use std::num::NonZeroUsize;
use std::rc::Rc;
use wasm_bindgen::JsCast;

#[derive(Clone, Debug)]
pub enum BlueMapEvent {
    ViewChanged(BlueMapCamera),
    Cursor(Option<Vec3>),
    CursorLeft,
    Click(Option<Vec3>, Option<u64>),
    ContextMenu(gpui::Point<Pixels>, Option<Vec3>, Option<u64>),
    Status(Option<String>),
}

#[derive(Clone, Copy)]
enum DragMode {
    Pan,
    Orbit,
}

struct Press {
    start: (f64, f64),
    last: (f64, f64),
    moved: bool,
    mode: DragMode,
}

struct HeightCache(LruCache<TileCoord, HeightGrid>);

impl HeightCache {
    fn new() -> Self {
        Self(LruCache::new(NonZeroUsize::new(48).unwrap()))
    }
}

impl HeightLookup for HeightCache {
    fn height_at(&self, x: f64, z: f64) -> Option<f64> {
        // Prefer finest LOD (1) first, then coarser LODs.
        for lod in 1..=3u8 {
            for (coord, grid) in self.0.iter() {
                if coord.lod == lod
                    && let Some(h) = grid.sample(x, z)
                {
                    return Some(h);
                }
            }
        }
        None
    }
}

pub struct BlueMapView {
    camera: BlueMapCamera,
    origin: (f64, f64),
    source: Option<BlueMapSource>,
    endpoints: Option<BlueMapEndpoints>,
    settings: MapSettings,
    atlas: Option<Rc<TextureAtlas>>,
    tile_grid: bool,
    distances: RenderDistances,
    hires_radius: f64,
    lowres_radius: f64,
    overlay: BlueMapOverlay,
    renderer: Option<WebGl2Renderer>,
    renderer_error: Option<String>,
    heights: HeightCache,
    active: TilePlan,
    pending_hires: HashSet<(i32, i32)>,
    failed_hires: HashSet<(i32, i32)>,
    pending_lowres: HashSet<TileCoord>,
    failed_lowres: HashSet<TileCoord>,
    generation: u64,
    visible: bool,
    dirty: bool,
    initialized_target_y: bool,
    press: Option<Press>,
    touch_last: Option<(f64, f64)>,
    touch_moved: bool,
    listening_pinch: bool,
    pinch: Option<((f64, f64), f64, f64)>,
}

impl EventEmitter<BlueMapEvent> for BlueMapView {}

fn coords(p: gpui::Point<Pixels>) -> (f64, f64) {
    (f32::from(p.x) as f64, f32::from(p.y) as f64)
}

impl Default for BlueMapView {
    fn default() -> Self {
        Self::new()
    }
}

impl BlueMapView {
    pub fn new() -> Self {
        Self {
            camera: BlueMapCamera::default(),
            origin: (0.0, 0.0),
            source: None,
            endpoints: None,
            settings: MapSettings::default(),
            atlas: None,
            tile_grid: false,
            distances: RenderDistances::default(),
            hires_radius: 112.0,
            lowres_radius: 1_800.0,
            overlay: BlueMapOverlay::default(),
            renderer: None,
            renderer_error: None,
            heights: HeightCache::new(),
            active: TilePlan::default(),
            pending_hires: HashSet::new(),
            failed_hires: HashSet::new(),
            pending_lowres: HashSet::new(),
            failed_lowres: HashSet::new(),
            generation: 0,
            visible: false,
            dirty: true,
            initialized_target_y: false,
            press: None,
            touch_last: None,
            touch_moved: false,
            listening_pinch: false,
            pinch: None,
        }
    }

    pub fn tile_grid(&self) -> bool {
        self.tile_grid
    }

    pub fn set_tile_grid(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.tile_grid = enabled;
        self.dirty = true;
        cx.notify();
    }

    pub fn render_distances(&self) -> RenderDistances {
        self.distances
    }

    pub fn set_render_distances(&mut self, distances: RenderDistances, cx: &mut Context<Self>) {
        self.distances = distances;
        self.dirty = true;
        cx.notify();
    }

    pub fn camera(&self) -> BlueMapCamera {
        self.camera
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.visible = visible;
        if visible {
            self.ensure_renderer(cx);
            if let Some(r) = &mut self.renderer {
                r.set_visible(true);
            }
            if self.source.is_some() && self.endpoints.is_none() {
                self.load_bundle(cx);
            }
            self.dirty = true;
        } else {
            self.press = None;
            self.touch_last = None;
            self.pinch = None;
            if let Some(r) = &mut self.renderer {
                r.set_visible(false);
            }
        }
        cx.notify();
    }

    pub fn set_source(&mut self, source: Option<BlueMapSource>, cx: &mut Context<Self>) {
        if self.source == source {
            return;
        }
        self.source = source;
        self.reset_state();
        if self.visible && self.source.is_some() {
            self.load_bundle(cx);
        }
        cx.notify();
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.reset_state();
        if self.visible && self.source.is_some() {
            self.load_bundle(cx);
        }
        cx.notify();
    }

    pub fn set_projection(&mut self, projection: BlueMapProjection, cx: &mut Context<Self>) {
        self.camera.projection = projection;
        self.dirty = true;
        cx.notify();
    }

    pub fn sync_from_2d(&mut self, cam2d: Camera2D, cx: &mut Context<Self>) {
        let terrain_y = self
            .heights
            .height_at(cam2d.center.x, cam2d.center.y)
            .unwrap_or(self.camera.target.y);
        self.camera = BlueMapCamera {
            projection: self.camera.projection,
            ..BlueMapCamera::from_2d(cam2d, terrain_y, self.camera.yaw, self.camera.pitch)
        };
        self.initialized_target_y = self
            .heights
            .height_at(cam2d.center.x, cam2d.center.y)
            .is_some();
        self.dirty = true;
        cx.notify();
    }

    pub fn set_overlay(&mut self, overlay: BlueMapOverlay, cx: &mut Context<Self>) {
        self.overlay = overlay;
        self.dirty = true;
        cx.notify();
    }

    pub fn highlight_block(&mut self, block: Option<Vec3>, cx: &mut Context<Self>) {
        if let Some(renderer) = &mut self.renderer {
            renderer.highlight = block;
            self.dirty = true;
            cx.notify();
        }
    }

    pub fn center_block(&mut self, block: Vec3, cx: &mut Context<Self>) {
        self.camera.target = block + Vec3::new(0.5, 0.5, 0.5);
        self.initialized_target_y = true;
        self.emit_camera_changed(cx);
    }

    pub fn zoom_by(&mut self, factor: f64, cx: &mut Context<Self>) {
        let cx_px = self.camera.size.0 * 0.5;
        let cy_px = self.camera.size.1 * 0.5;
        self.camera.zoom_at(cx_px, cy_px, factor);
        self.emit_camera_changed(cx);
    }

    pub fn reset_orientation(&mut self, cx: &mut Context<Self>) {
        self.camera.reset_orientation();
        self.emit_camera_changed(cx);
    }

    fn reset_state(&mut self) {
        self.generation += 1;
        self.endpoints = None;
        self.atlas = None;
        self.active = TilePlan::default();
        self.pending_hires.clear();
        self.failed_hires.clear();
        self.pending_lowres.clear();
        self.failed_lowres.clear();
        self.heights.0.clear();
        self.initialized_target_y = false;
        if let Some(r) = &mut self.renderer {
            r.clear_tiles();
        }
        self.dirty = true;
    }

    fn ensure_renderer(&mut self, cx: &mut Context<Self>) {
        if self.renderer.is_some() || self.renderer_error.is_some() {
            return;
        }
        match WebGl2Renderer::new() {
            Ok(mut renderer) => {
                if let Some(atlas) = &self.atlas {
                    let _ = renderer.upload_atlas(atlas);
                }
                renderer.set_visible(self.visible);
                self.renderer = Some(renderer);
            }
            Err(err) => {
                self.renderer_error = Some(err.clone());
                cx.emit(BlueMapEvent::Status(Some(format!("BlueMap WebGL2: {err}"))));
            }
        }
    }

    fn load_bundle(&mut self, cx: &mut Context<Self>) {
        let Some(source) = self.source.clone() else {
            return;
        };
        self.generation += 1;
        let generation = self.generation;
        cx.emit(BlueMapEvent::Status(Some("Loading BlueMap…".into())));
        cx.spawn(async move |this, cx| {
            let result = loader::load_map_bundle(&source).await;
            let _ = this.update(cx, |view, cx| {
                if generation != view.generation {
                    return;
                }
                match result {
                    Ok(bundle) => {
                        view.hires_radius = bundle.root.hires_slider_default;
                        view.lowres_radius = bundle.root.lowres_slider_default;
                        view.endpoints = Some(bundle.endpoints);
                        view.settings = bundle.settings;
                        let atlas = Rc::new(bundle.atlas);
                        view.ensure_renderer(cx);
                        if let Some(r) = &mut view.renderer
                            && let Err(e) = r.upload_atlas(&atlas)
                        {
                            cx.emit(BlueMapEvent::Status(Some(format!(
                                "BlueMap atlas error: {e}"
                            ))));
                            return;
                        }
                        view.atlas = Some(atlas);
                        view.dirty = true;
                        cx.emit(BlueMapEvent::Status(None));
                        cx.notify();
                    }
                    Err(e) => {
                        cx.emit(BlueMapEvent::Status(Some(format!("BlueMap: {e}"))));
                    }
                }
            });
        })
        .detach();
    }

    fn emit_camera_changed(&mut self, cx: &mut Context<Self>) {
        self.dirty = true;
        cx.emit(BlueMapEvent::ViewChanged(self.camera));
        cx.notify();
    }

    fn schedule_tiles(&mut self, cx: &mut Context<Self>) {
        let (Some(endpoints), Some(atlas)) = (self.endpoints.clone(), self.atlas.clone()) else {
            return;
        };
        let generation = self.generation;

        // Lowres tiles (up to 4 concurrent)
        for &coord in &self.active.lowres {
            if self.pending_lowres.len() >= 4 {
                break;
            }
            if self
                .renderer
                .as_ref()
                .is_some_and(|r| r.has_lowres_tile(&coord))
                || self.pending_lowres.contains(&coord)
                || self.failed_lowres.contains(&coord)
            {
                continue;
            }
            self.pending_lowres.insert(coord);
            let endpoints = endpoints.clone();
            let settings = self.settings.clone();
            cx.spawn(async move |this, cx| {
                let res =
                    loader::load_lowres_tile(&endpoints, &settings, coord.lod, coord.x, coord.z)
                        .await;
                let _ = this.update(cx, |view, cx| {
                    if generation != view.generation {
                        return;
                    }
                    view.pending_lowres.remove(&coord);
                    // A late response from the previous view must not evict a visible tile.
                    // Schedule another paint now that a request slot is available.
                    cx.notify();
                    if !view.active.lowres.contains(&coord) {
                        return;
                    }
                    match res {
                        Ok(Some(tile)) => {
                            if let Some(r) = &mut view.renderer {
                                let _ = r.upload_lowres_tile(&tile);
                            }
                            view.heights.0.put(coord, tile.height_grid);
                            if !view.initialized_target_y
                                && let Some(h) = view
                                    .heights
                                    .height_at(view.camera.target.x, view.camera.target.z)
                            {
                                view.camera.target.y = h;
                                view.initialized_target_y = true;
                            }
                            view.dirty = true;
                        }
                        Ok(None) | Err(_) => {
                            view.failed_lowres.insert(coord);
                        }
                    }
                });
            })
            .detach();
        }

        // Hires tiles (up to 6 concurrent)
        for &(tx, tz) in &self.active.hires {
            if self.pending_hires.len() >= 6 {
                break;
            }
            if self
                .renderer
                .as_ref()
                .is_some_and(|r| r.has_hires_tile(&(tx, tz)))
                || self.pending_hires.contains(&(tx, tz))
                || self.failed_hires.contains(&(tx, tz))
            {
                continue;
            }
            self.pending_hires.insert((tx, tz));
            let endpoints = endpoints.clone();
            let settings = self.settings.clone();
            let atlas = Rc::clone(&atlas);
            cx.spawn(async move |this, cx| {
                let res = loader::load_hires_tile(&endpoints, &settings, &atlas, tx, tz).await;
                let _ = this.update(cx, |view, cx| {
                    if generation != view.generation {
                        return;
                    }
                    view.pending_hires.remove(&(tx, tz));
                    // A late response from the previous view must not evict a visible tile.
                    // Schedule another paint now that a request slot is available.
                    cx.notify();
                    if !view.active.hires.contains(&(tx, tz)) {
                        return;
                    }
                    match res {
                        Ok(Some(mesh)) => {
                            if !view.initialized_target_y
                                && let Some(avg_y) = mesh.average_y
                            {
                                view.camera.target.y = avg_y;
                                view.initialized_target_y = true;
                            }
                            if let Some(r) = &mut view.renderer {
                                let _ = r.upload_hires_tile(&mesh);
                            }
                            view.dirty = true;
                        }
                        Ok(None) | Err(_) => {
                            view.failed_hires.insert((tx, tz));
                        }
                    }
                });
            })
            .detach();
        }
    }

    fn listen_pinch(cx: &mut Context<Self>) {
        const EVENTS: [&str; 4] = ["touchstart", "touchmove", "touchend", "touchcancel"];
        let Some(window) = web_sys::window() else {
            return;
        };
        let view = cx.weak_entity();
        let mut app = cx.to_async();
        let listener = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::TouchEvent)>::new(
            move |event: web_sys::TouchEvent| {
                let _ = view.update(&mut app, |v, cx| v.handle_pinch(event, cx));
            },
        );
        for name in EVENTS {
            let _ =
                window.add_event_listener_with_callback(name, listener.as_ref().unchecked_ref());
        }
        cx.on_release(move |_, _| {
            for name in EVENTS {
                let _ = window
                    .remove_event_listener_with_callback(name, listener.as_ref().unchecked_ref());
            }
        })
        .detach();
    }

    fn handle_pinch(&mut self, event: web_sys::TouchEvent, cx: &mut Context<Self>) {
        if !self.visible {
            return;
        }
        let touches = event.target_touches();
        let count = touches.length();
        if count < 2 || event.type_() == "touchcancel" {
            self.pinch = None;
            return;
        }
        let pos = |idx| {
            let t = touches.item(idx).unwrap();
            (
                t.client_x() as f64 - self.origin.0,
                t.client_y() as f64 - self.origin.1,
            )
        };
        let a = pos(0);
        let b = pos(1);
        let center = ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
        let dist = (a.0 - b.0).hypot(a.1 - b.1);
        let angle = (b.1 - a.1).atan2(b.0 - a.0);

        if self.pinch.is_none() {
            let (w, h) = self.camera.size;
            if a.0 < 0.0 || a.1 < 0.0 || a.0 >= w || a.1 >= h {
                return;
            }
            self.touch_last = None;
            self.pinch = Some((center, dist, angle));
            return;
        }
        let prev = self.pinch.replace((center, dist, angle));
        if event.type_() == "touchmove"
            && let Some((prev_center, prev_dist, prev_angle)) = prev
        {
            if dist > 1.0 && prev_dist > 1.0 {
                self.camera.zoom_at(center.0, center.1, prev_dist / dist);
            }
            let mut d_angle = angle - prev_angle;
            while d_angle > std::f64::consts::PI {
                d_angle -= std::f64::consts::TAU;
            }
            while d_angle < -std::f64::consts::PI {
                d_angle += std::f64::consts::TAU;
            }
            if self.camera.projection == BlueMapProjection::Perspective {
                self.camera.yaw -= d_angle;
            }
            self.camera.pan_screen(prev_center, center);
            self.emit_camera_changed(cx);
        }
    }

    fn handle_touch(&mut self, e: &TouchDragEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.visible || self.pinch.is_some() {
            return;
        }
        let raw = coords(e.position);
        let p = (raw.0 - self.origin.0, raw.1 - self.origin.1);
        match e.phase {
            TouchPhase::Started => {
                window.prevent_default();
                self.touch_last = Some(p);
                self.touch_moved = false;
            }
            TouchPhase::Moved => {
                if let Some(prev) = self.touch_last.replace(p) {
                    if (p.0 - prev.0).hypot(p.1 - prev.1) > 2.0 {
                        self.touch_moved = true;
                    }
                    self.camera.pan_screen(prev, p);
                    self.emit_camera_changed(cx);
                }
            }
            TouchPhase::Ended => {
                let was_moved = self.touch_moved;
                self.touch_last = None;
                self.touch_moved = false;
                if !was_moved {
                    let hit = hit_test(&self.camera, p.0, p.1, &self.overlay, &self.heights);
                    let world = self.camera.ground_point(p.0, p.1);
                    cx.emit(BlueMapEvent::Click(world, hit));
                }
            }
            TouchPhase::Cancelled => {
                self.touch_last = None;
                self.touch_moved = false;
            }
        }
    }

    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let origin = coords(bounds.origin);
        let size_px = (
            f32::from(bounds.size.width) as f64,
            f32::from(bounds.size.height) as f64,
        );
        self.origin = origin;
        if self.camera.size != size_px && size_px.0 > 0.0 && size_px.1 > 0.0 {
            self.camera.size = size_px;
            self.dirty = true;
            cx.emit(BlueMapEvent::ViewChanged(self.camera));
        }

        let dpr = window.scale_factor() as f64;
        if let Some(renderer) = &mut self.renderer {
            renderer.set_visible(self.visible);
            if self.visible && size_px.0 > 0.0 && size_px.1 > 0.0 {
                renderer.sync_viewport(origin.0, origin.1, size_px.0, size_px.1, dpr);
            }
        }

        if !self.visible {
            return;
        }

        let (detail, terrain) = self
            .distances
            .resolve(self.hires_radius, self.lowres_radius);
        self.active = plan_visible_tiles(&self.camera, &self.settings, detail, terrain);
        self.schedule_tiles(cx);

        if self.dirty {
            // Keep the height samples used by overlays resident with their terrain.
            for coord in &self.active.lowres {
                self.heights.0.promote(coord);
            }
            if let Some(renderer) = &mut self.renderer {
                renderer.render(
                    &self.camera,
                    &self.settings,
                    &self.active,
                    self.tile_grid,
                    &self.overlay,
                    &self.heights,
                );
            }
            self.dirty = false;
        }

        // Keep a distant block visible even when its faces cover only a pixel.
        if let Some(b) = self.renderer.as_ref().and_then(|r| r.highlight)
            && let Some((x, y, _)) = self.camera.project(b + Vec3::new(0.5, 0.5, 0.5))
            && let Some((x0, y0, _)) = self.camera.project(b)
            && (x - x0).hypot(y - y0) < 8.
        {
            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                for (radius, color) in [(9., 0x101317), (8., 0xffc344), (6., 0x101317)] {
                    let r = px(radius);
                    window.paint_quad(quad(
                        Bounds::new(
                            point(px((origin.0 + x) as f32) - r, px((origin.1 + y) as f32) - r),
                            size(r * 2., r * 2.),
                        ),
                        r,
                        rgba(0),
                        px(if radius == 8. { 2. } else { 1. }),
                        rgb(color),
                        BorderStyle::Solid,
                    ));
                }
            });
        }

        // Paint crisp GPUI projected 3D marker pins & labels over the transparent map viewport.
        let projected = project_markers(&self.camera, &self.overlay, &self.heights);
        if projected.is_empty() {
            return;
        }

        let font = window.text_style().font();
        let label_size = px(11.0);
        let label_h = px(15.0);
        let mut occupied: Vec<(f64, f64, f64, f64)> = Vec::new();

        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for marker in &projected {
                let sx = origin.0 + marker.screen_x;
                let sy = origin.1 + marker.screen_y;
                let r = if marker.selected { 7.5 } else { 5.5 };
                let ring_r = r + 2.0;

                window.paint_quad(
                    fill(
                        Bounds::new(
                            point(px((sx - ring_r) as f32), px((sy - ring_r) as f32)),
                            size(px((ring_r * 2.0) as f32), px((ring_r * 2.0) as f32)),
                        ),
                        rgba(0x101317e6),
                    )
                    .corner_radii(px(ring_r as f32)),
                );
                window.paint_quad(
                    fill(
                        Bounds::new(
                            point(px((sx - r) as f32), px((sy - r) as f32)),
                            size(px((r * 2.0) as f32), px((r * 2.0) as f32)),
                        ),
                        rgb(marker.color),
                    )
                    .corner_radii(px(r as f32)),
                );

                if let Some(text) = &marker.label
                    && !text.is_empty()
                {
                    let label_text: SharedString = text.clone().into();
                    let run = TextRun {
                        len: label_text.len(),
                        font: font.clone(),
                        color: rgb(0xf4f8fc).into(),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    };
                    let shaped =
                        window
                            .text_system()
                            .shape_line(label_text, label_size, &[run], None);
                    let pad_x = 6.0;
                    let pad_y = 2.5;
                    let bw = f32::from(shaped.width) as f64 + pad_x * 2.0;
                    let bh = f32::from(label_h) as f64 + pad_y * 2.0;
                    let bx = sx - bw * 0.5;
                    let by = sy - ring_r - bh - 4.0;

                    let overlaps = !marker.selected
                        && occupied.iter().any(|&(ox, oy, ow, oh)| {
                            bx < ox + ow + 4.0
                                && bx + bw + 4.0 > ox
                                && by < oy + oh + 2.0
                                && by + bh + 2.0 > oy
                        });
                    if overlaps {
                        continue;
                    }
                    occupied.push((bx, by, bw, bh));

                    let border = if marker.selected {
                        rgba(0xffbc53cc)
                    } else {
                        rgba(0xe7eff744)
                    };
                    window.paint_quad(quad(
                        Bounds::new(
                            point(px(bx as f32), px(by as f32)),
                            size(px(bw as f32), px(bh as f32)),
                        ),
                        px(6.0),
                        rgba(0x101317d8),
                        px(1.0),
                        border,
                        BorderStyle::Solid,
                    ));
                    let _ = shaped.paint(
                        point(px((bx + pad_x) as f32), px((by + pad_y) as f32)),
                        label_h,
                        TextAlign::Left,
                        None,
                        window,
                        cx,
                    );
                }
            }
        });
    }
}

impl Render for BlueMapView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.listening_pinch {
            Self::listen_pinch(cx);
            self.listening_pinch = true;
        }
        let this = cx.entity();
        div()
            .id("bluemap-surface")
            .size_full()
            .overflow_hidden()
            .on_hover(cx.listener(|_, hovered: &bool, _, cx| {
                if !hovered {
                    cx.emit(BlueMapEvent::CursorLeft);
                }
            }))
            .on_scroll(cx.listener(|v, e: &ScrollEvent, _, cx| {
                if e.source == ScrollSource::Touch {
                    return;
                }
                let d = coords(e.delta.pixel_delta(px(32.0)));
                let raw = coords(e.position);
                let p = (raw.0 - v.origin.0, raw.1 - v.origin.1);
                let factor = (2.0_f64).powf(-d.1 / 280.0);
                v.camera.zoom_at(p.0, p.1, factor);
                v.emit_camera_changed(cx);
            }))
            .on_pinch(cx.listener(|v, e: &PinchEvent, _, cx| {
                let raw = coords(e.position);
                let p = (raw.0 - v.origin.0, raw.1 - v.origin.1);
                let factor = 1.0 / (1.0 + e.delta as f64).max(0.05);
                v.camera.zoom_at(p.0, p.1, factor);
                v.emit_camera_changed(cx);
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, e: &MouseDownEvent, _, _| {
                    let raw = coords(e.position);
                    let p = (raw.0 - v.origin.0, raw.1 - v.origin.1);
                    let mode = if e.modifiers.alt || e.modifiers.shift {
                        DragMode::Orbit
                    } else {
                        DragMode::Pan
                    };
                    v.press = Some(Press {
                        start: p,
                        last: p,
                        moved: false,
                        mode,
                    });
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|v, e: &MouseDownEvent, _, _| {
                    let raw = coords(e.position);
                    let p = (raw.0 - v.origin.0, raw.1 - v.origin.1);
                    v.press = Some(Press {
                        start: p,
                        last: p,
                        moved: false,
                        mode: DragMode::Orbit,
                    });
                }),
            )
            .on_mouse_move(cx.listener(|v, e: &MouseMoveEvent, _, cx| {
                let raw = coords(e.position);
                let p = (raw.0 - v.origin.0, raw.1 - v.origin.1);
                if let Some(press) = &mut v.press {
                    if (p.0 - press.start.0).hypot(p.1 - press.start.1) > 3.0 {
                        press.moved = true;
                    }
                    if press.moved {
                        let prev = press.last;
                        press.last = p;
                        match press.mode {
                            DragMode::Pan => v.camera.pan_screen(prev, p),
                            DragMode::Orbit => v.camera.orbit(p.0 - prev.0, p.1 - prev.1),
                        }
                        v.emit_camera_changed(cx);
                    }
                }
                cx.emit(BlueMapEvent::Cursor(v.camera.ground_point(p.0, p.1)));
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|v, e: &MouseUpEvent, _, cx| {
                    let raw = coords(e.position);
                    let p = (raw.0 - v.origin.0, raw.1 - v.origin.1);
                    if let Some(press) = v.press.take()
                        && !press.moved
                    {
                        let hit = hit_test(&v.camera, p.0, p.1, &v.overlay, &v.heights);
                        let world = v.camera.ground_point(p.0, p.1);
                        cx.emit(BlueMapEvent::Click(world, hit));
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Right,
                cx.listener(|v, e: &MouseUpEvent, _, cx| {
                    let raw = coords(e.position);
                    let p = (raw.0 - v.origin.0, raw.1 - v.origin.1);
                    if let Some(press) = v.press.take()
                        && !press.moved
                        && (p.0 - press.start.0).hypot(p.1 - press.start.1) <= 3.0
                    {
                        let hit = hit_test(&v.camera, p.0, p.1, &v.overlay, &v.heights);
                        let block = v
                            .camera
                            .screen_ray(p.0, p.1)
                            .and_then(|ray| v.renderer.as_ref()?.pick(ray, &v.active, &v.settings));
                        cx.emit(BlueMapEvent::ContextMenu(e.position, block, hit));
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|v, _, _, _| {
                    v.press = None;
                }),
            )
            .on_mouse_up_out(
                MouseButton::Right,
                cx.listener(|v, _, _, _| {
                    v.press = None;
                }),
            )
            .child(
                canvas(
                    |b, w, _| w.insert_hitbox(b, Default::default()),
                    move |b, hitbox, w, cx| {
                        this.update(cx, |v, cx| v.paint(b, w, cx));
                        w.on_mouse_event(move |e: &TouchDragEvent, phase, w, cx| {
                            if phase != DispatchPhase::Bubble {
                                return;
                            }
                            if e.phase == TouchPhase::Started
                                && (!hitbox.is_hovered(w) || w.default_prevented())
                            {
                                return;
                            }
                            this.update(cx, |v, cx| v.handle_touch(e, w, cx));
                        });
                    },
                )
                .size_full(),
            )
    }
}
