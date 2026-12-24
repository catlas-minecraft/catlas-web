use super::*;
use gpui::{
    Bounds, Context, EventEmitter, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PathBuilder, PinchEvent, Pixels, RenderImage, ScrollEvent, ScrollSource, Window, canvas, div,
    fill, point, prelude::*, px, rgb, rgba, size,
};
use lru::LruCache;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, ImageBitmap};

#[wasm_bindgen::prelude::wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = Date, js_name = now)]
    fn now_ms() -> f64;
    #[wasm_bindgen(js_namespace = Date, js_name = parse)]
    fn parse_date_ms(s: &str) -> f64;
}

struct RasterTile {
    bitmap: Option<ImageBitmap>,
    until: f64,
}

pub fn template_id(template: &str) -> String {
    format!("{:x}", Sha256::digest(template.as_bytes()))
}

async fn load(template: &str, url: &str, reload: bool) -> Result<RasterTile, JsValue> {
    use web_sys::{Headers, RequestCache, RequestCredentials, RequestInit, Response};
    let window = web_sys::window().unwrap();
    let headers = Headers::new()?;
    // Accept keeps arbitrary third-party tile URLs free of custom-header preflights.
    headers.set(
        "Accept",
        &format!(
            "image/*, application/x-catlas-{}{};q=0",
            template_id(template),
            if reload { "-reload" } else { "" }
        ),
    )?;
    let init = RequestInit::new();
    init.set_headers_headers(&headers);
    init.set_credentials(RequestCredentials::Omit);
    init.set_cache(RequestCache::NoStore);
    let started = now_ms();
    let response: Response = JsFuture::from(window.fetch_with_str_and_init(url, &init))
        .await?
        .dyn_into()?;
    let now = now_ms();
    let headers = response.headers();
    let until = match headers
        .get("X-Catlas-Until")?
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|v| v.is_finite())
    {
        Some(until) => until,
        None => {
            let cache_control = headers.get("Cache-Control")?;
            let expires_ms = headers.get("Expires")?.map(|s| {
                let parsed = parse_date_ms(&s);
                parsed.is_finite().then_some(parsed)
            });
            let date_ms = headers.get("Date")?.and_then(|s| {
                let parsed = parse_date_ms(&s);
                parsed.is_finite().then_some(parsed)
            });
            let age = headers.get("Age")?;
            cache_deadline(
                CacheHeaders {
                    cache_control: cache_control.as_deref(),
                    expires_ms,
                    date_ms,
                    age: age.as_deref(),
                },
                response.status(),
                started,
                now,
            )
        }
    };
    if response.status() == 404 {
        return Ok(RasterTile {
            bitmap: None,
            until,
        });
    }
    if !response.ok() {
        return Err(response.status().into());
    }
    let blob = JsFuture::from(response.blob()?).await?.dyn_into()?;
    let bitmap = JsFuture::from(window.create_image_bitmap_with_blob(&blob)?)
        .await?
        .dyn_into()?;
    Ok(RasterTile {
        bitmap: Some(bitmap),
        until,
    })
}
struct Press {
    start: Point,
    last: Point,
    moved: bool,
    drag: Option<LayerId>,
}
pub struct Map {
    pub camera: Camera,
    pub scene: Scene,
    pub overlay: LayerGroup,
    range: RangeInclusive<f64>,
    enabled: bool,
    layer: TileLayer,
    tile_generation: u64,
    origin: Point,
    press: Option<Press>,
    preview: HashMap<LayerId, Shape>,
    tiles: LruCache<Tile, RasterTile>,
    reload: HashSet<Tile>,
    cleared_view: Option<Camera>,
    pending: HashSet<Tile>,
    failed: HashSet<Tile>,
    raster: HtmlCanvasElement,
    signature: Option<[f64; 5]>,
    image: Option<Arc<RenderImage>>,
}
impl EventEmitter<MapEvent> for Map {}
fn coords(p: gpui::Point<Pixels>) -> Point {
    Point::new(f32::from(p.x) as f64, f32::from(p.y) as f64)
}
fn pixels(p: Point) -> gpui::Point<Pixels> {
    point(px(p.x as f32), px(p.y as f32))
}
impl Map {
    pub fn new(layer: TileLayer, projection: Projection) -> Self {
        let raster = web_sys::window()
            .unwrap()
            .document()
            .unwrap()
            .create_element("canvas")
            .unwrap()
            .dyn_into()
            .unwrap();
        Self {
            camera: Camera::new(projection),
            scene: Scene::default(),
            overlay: LayerGroup::default(),
            range: *layer.native.start() as f64..=(*layer.native.end() as f64 + 5.),
            enabled: true,
            layer,
            tile_generation: 0,
            origin: Point::default(),
            press: None,
            preview: HashMap::new(),
            reload: HashSet::new(),
            cleared_view: None,
            tiles: LruCache::new(128.try_into().unwrap()),
            pending: HashSet::new(),
            failed: HashSet::new(),
            raster,
            signature: None,
            image: None,
        }
    }
    pub fn center(mut self, p: Point) -> Self {
        self.camera.center = p;
        self
    }
    pub fn zoom_range(mut self, r: RangeInclusive<f64>) -> Self {
        self.range = r;
        self
    }
    pub fn zoom(mut self, z: f64) -> Self {
        self.camera.zoom = z.clamp(*self.range.start(), *self.range.end());
        self
    }
    /// Cancel the current gesture before reusing layer IDs for different features.
    pub fn cancel_press(&mut self) {
        self.press = None;
        self.preview.clear();
    }
    pub fn dragging(&self) -> bool {
        self.press
            .as_ref()
            .is_some_and(|press| press.drag.is_some())
    }
    /// Override visible shapes until release. Hit testing and the spatial index
    /// keep using the original geometry throughout the gesture.
    pub fn preview_drag(
        &mut self,
        mut shape: impl FnMut(&Graphic) -> Option<Shape>,
        cx: &mut Context<Self>,
    ) {
        self.preview.clear();
        for g in self.scene.visible(self.camera) {
            if let Some(replacement) = shape(g) {
                self.preview.insert(g.id, replacement);
            }
        }
        cx.notify()
    }
    pub fn add_layer(&mut self, layer: impl Layer, cx: &mut Context<Self>) {
        self.scene.add_layer(layer);
        cx.notify()
    }
    pub fn remove_layer(&mut self, id: LayerId, cx: &mut Context<Self>) {
        self.scene.remove_layer(id);
        cx.notify()
    }
    pub fn set_layers(&mut self, layers: LayerGroup, cx: &mut Context<Self>) {
        self.preview.clear();
        self.scene = layers.into();
        cx.notify()
    }
    /// Replace the basemap without changing the camera or vector layers.
    pub fn set_tile_layer(&mut self, layer: TileLayer, cx: &mut Context<Self>) {
        self.enabled = true;
        self.range = *layer.native.start() as f64..=(*layer.native.end() as f64 + 5.);
        self.camera.zoom = self
            .camera
            .zoom
            .clamp(*self.range.start(), *self.range.end());
        self.layer = layer;
        self.retry(cx);
    }
    pub fn tile_template(&self) -> &str {
        if self.enabled {
            &self.layer.template
        } else {
            ""
        }
    }
    pub fn reload_visible(&mut self) {
        self.reload = self.layer.visible(self.camera).into_iter().collect();
    }
    pub fn clear_tile_layer(&mut self, cx: &mut Context<Self>) {
        self.enabled = false;
        self.retry(cx);
    }
    /// Preserve the displayed frame until the camera moves, without refilling storage.
    pub fn forget_tiles(&mut self) {
        self.cleared_view = Some(self.camera);
    }
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        self.cleared_view = None;
        self.reload.clear();
        self.tile_generation += 1;
        self.pending.clear();
        self.failed.clear();
        self.tiles.clear();
        self.signature = None;
        cx.notify()
    }
    pub fn zoom_at(&mut self, p: Point, delta: f64, cx: &mut Context<Self>) {
        let z = (self.camera.zoom + delta).clamp(*self.range.start(), *self.range.end());
        self.camera.zoom_at(p, z);
        self.changed(cx);
    }
    fn changed(&self, cx: &mut Context<Self>) {
        cx.emit(MapEvent::ViewChanged(self.camera));
        cx.notify()
    }
    fn request(&mut self, t: Tile, cx: &mut Context<Self>) {
        if self.pending.len() >= 8
            || self.tiles.contains(&t)
            || self.failed.contains(&t)
            || !self.pending.insert(t)
        {
            return;
        }
        let url = self.layer.url(t);
        let template = self.layer.template.clone();
        let reload = self.reload.remove(&t);
        let generation = self.tile_generation;
        cx.spawn(async move |this, cx| {
            let result = load(&template, &url, reload).await;
            let _ = this.update(cx, |map, cx| {
                // A previous layer can have an in-flight request for the same tile.
                if generation != map.tile_generation {
                    return;
                }
                map.pending.remove(&t);
                match result {
                    Ok(mut img) => {
                        // Immediately stale entries remain drawable for this visit only.
                        if img.until <= now_ms() {
                            img.until = 0.;
                        }
                        map.tiles.put(t, img);
                        map.signature = None;
                    }
                    Err(_) => {
                        map.failed.insert(t);
                    }
                }
                cx.notify()
            });
        })
        .detach()
    }
    // Rasterize only when the camera or decoded tiles change. Keeping one viewport
    // texture lets the browser sample the original PNGs with smoothing disabled.
    fn background(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), JsValue> {
        let c = self.camera;
        let ratio = window.scale_factor() as f64;
        let width = (c.size.x * ratio).round() as u32;
        let height = (c.size.y * ratio).round() as u32;
        if width == 0 || height == 0 {
            return Ok(());
        }
        if let Some(old) = self.cleared_view
            && (old.center != c.center || old.zoom != c.zoom || old.size != c.size)
        {
            self.retry(cx);
        }
        let tiles = if self.enabled {
            self.layer.visible(c)
        } else {
            vec![]
        };
        // The visible set must fit even on an ultrawide display, otherwise
        // evicting an on-screen tile schedules another download every frame.
        let capacity = 128.max(tiles.len() + 8);
        if self.tiles.cap().get() != capacity {
            self.tiles.resize(capacity.try_into().unwrap());
        }
        self.failed.retain(|tile| tiles.contains(tile));
        // Avoid a fetch/redraw loop for no-cache, no-store and max-age=0.
        let now = now_ms();
        let discard: Vec<_> = self
            .tiles
            .iter()
            .filter(|(t, entry)| entry.until <= now && (entry.until != 0. || !tiles.contains(t)))
            .map(|(t, _)| *t)
            .collect();
        for t in discard {
            self.tiles.pop(&t);
            self.signature = None;
        }
        if self.cleared_view.is_none() {
            for t in &tiles {
                self.request(*t, cx)
            }
        }
        let key = [
            c.center.x,
            c.center.y,
            c.zoom,
            c.size.x * ratio,
            c.size.y * ratio,
        ];
        if self.signature != Some(key) {
            self.raster.set_width(width);
            self.raster.set_height(height);
            let ctx: CanvasRenderingContext2d =
                self.raster.get_context("2d")?.unwrap().dyn_into()?;
            ctx.set_image_smoothing_enabled(!self.layer.nearest);
            let mut any = false;
            let mut draws = Vec::with_capacity(tiles.len());
            let mut missing = HashSet::new();
            let target_zoom = tiles.first().map_or(0, |t| t.z);
            for t in tiles {
                let mut source = t;
                if !self.tiles.contains(&t) {
                    missing.insert(t);
                }
                while !self.tiles.contains(&source) && source.z > *self.layer.native.start() {
                    source = source.parent().unwrap();
                }
                draws.push((t, source));
            }
            // While zooming out, reuse only cached descendants of pending tiles.
            // Scan the bounded cache, never enumerate 4^levels possible children.
            if !missing.is_empty() {
                let start = draws.len();
                for (child, entry) in self.tiles.iter() {
                    if entry.bitmap.is_some()
                        && child.z > target_zoom
                        && child
                            .ancestor(target_zoom)
                            .is_some_and(|t| missing.contains(&t))
                    {
                        draws.push((*child, *child));
                    }
                }
                draws[start..].sort_unstable_by_key(|(tile, _)| tile.z);
            }
            for (t, source) in draws {
                let Some(bitmap) = self
                    .tiles
                    .get(&source)
                    .and_then(|tile| tile.bitmap.as_ref())
                else {
                    continue;
                };
                let (a, b) = self.layer.rect(c, t);
                let a = a * ratio;
                let b = b * ratio;
                let factor = 2f64.powi((t.z - source.z) as i32);
                let sw = bitmap.width() as f64 / factor;
                let sh = bitmap.height() as f64 / factor;
                let sx = (t.x as f64).rem_euclid(factor) * sw;
                let sy = (t.y as f64).rem_euclid(factor) * sh;
                let (x, y) = (a.x.round(), a.y.round());
                let (w, h) = (b.x.round() - x, b.y.round() - y);
                if w <= 0. || h <= 0. {
                    continue;
                }
                // A finer fallback can overlap a coarser one, including transparent pixels.
                if t.z > target_zoom {
                    ctx.clear_rect(x, y, w, h);
                }
                ctx.draw_image_with_image_bitmap_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
                    bitmap, sx, sy, sw, sh, x, y, w, h,
                )?;
                any = true;
            }
            if let Some(img) = self.image.take() {
                let _ = window.drop_image(img);
            }
            if any {
                let mut bytes = ctx
                    .get_image_data(0., 0., width as f64, height as f64)?
                    .data()
                    .0;
                for pixel in bytes.as_chunks_mut::<4>().0 {
                    pixel.swap(0, 2)
                }
                let frame =
                    image::Frame::new(image::RgbaImage::from_raw(width, height, bytes).unwrap());
                self.image = Some(Arc::new(RenderImage::new([frame])));
            }
            self.signature = Some(key)
        }
        if let Some(img) = &self.image {
            let _ = window.paint_image(bounds, bounds, Default::default(), img.clone(), 0, false);
        }
        Ok(())
    }
    fn paint(&mut self, b: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.origin = coords(b.origin);
        let s = Point::new(
            f32::from(b.size.width) as f64,
            f32::from(b.size.height) as f64,
        );
        if self.camera.size != s {
            self.camera.size = s;
            self.changed(cx)
        }
        let _ = self.background(b, window, cx);
        let screen = |p| pixels(self.origin + self.camera.screen(p));
        for (g, shape) in self
            .scene
            .visible(self.camera)
            .into_iter()
            .map(|g| (g, self.preview.get(&g.id).unwrap_or(&g.shape)))
            .chain(self.overlay.0.iter().map(|g| (g, &g.shape)))
        {
            match shape {
                Shape::Circle(p, r) => {
                    for (radius, color) in [(r + 1.5, 0x16212f), (*r, g.color)] {
                        let r = px(radius as f32);
                        let pos = screen(*p) - point(r, r);
                        window.paint_quad(
                            fill(Bounds::new(pos, size(r * 2., r * 2.)), rgb(color))
                                .corner_radii(r),
                        );
                    }
                }
                Shape::Line(points) | Shape::Polygon(points) => {
                    let polygon = matches!(shape, Shape::Polygon(_));
                    for solid in [true, false] {
                        if (solid && !polygon) || points.len() < 2 {
                            continue;
                        }
                        let mut path = if solid {
                            PathBuilder::fill()
                        } else {
                            PathBuilder::stroke(px(g.width as f32))
                        };
                        path.move_to(screen(points[0]));
                        for p in &points[1..] {
                            path.line_to(screen(*p))
                        }
                        if polygon {
                            path.close()
                        }
                        if let Ok(path) = path.build() {
                            window.paint_path(
                                path,
                                rgba(g.color << 8 | if solid { 60 } else { 255 }),
                            );
                        }
                    }
                }
            }
        }
    }
}
impl Render for Map {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        div()
            .id("map-surface")
            .on_hover(cx.listener(|_, hovered: &bool, _, cx| {
                if !hovered {
                    cx.emit(MapEvent::CursorLeft)
                }
            }))
            .size_full()
            .overflow_hidden()
            .bg(rgb(0x263547))
            .on_scroll(cx.listener(|m, e: &ScrollEvent, _, cx| {
                let d = coords(e.delta.pixel_delta(px(32.)));
                if e.source == ScrollSource::Touch || e.modifiers.shift {
                    m.camera.pan(d);
                    m.changed(cx)
                } else {
                    m.zoom_at(coords(e.position) - m.origin, d.y / 300., cx)
                }
            }))
            .on_pinch(cx.listener(|m, e: &PinchEvent, _, cx| {
                m.zoom_at(
                    coords(e.position) - m.origin,
                    (1. + e.delta as f64).max(0.01).log2(),
                    cx,
                )
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|m, e: &MouseDownEvent, _, cx| {
                    let p = coords(e.position) - m.origin;
                    cx.emit(MapEvent::Context(
                        m.camera.world(p),
                        m.scene.hit(m.camera, p).map(|g| g.id),
                    ))
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|m, e: &MouseDownEvent, _, _| {
                    let p = coords(e.position) - m.origin;
                    m.press = Some(Press {
                        start: p,
                        last: p,
                        moved: false,
                        drag: m
                            .scene
                            .hit(m.camera, p)
                            .filter(|g| g.draggable)
                            .map(|g| g.id),
                    })
                }),
            )
            .on_mouse_move(cx.listener(|m, e: &MouseMoveEvent, _, cx| {
                let p = coords(e.position) - m.origin;
                if let Some(press) = &mut m.press {
                    if (p - press.start).length() > 3. {
                        press.moved = true
                    }
                    if press.moved {
                        let delta = p - press.last;
                        press.last = p;
                        if let Some(id) = press.drag {
                            cx.emit(MapEvent::Drag(id, m.camera.world(p)))
                        } else {
                            m.camera.pan(delta);
                            m.changed(cx)
                        }
                    }
                }
                cx.emit(MapEvent::Cursor(m.camera.world(p)))
            }))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|m, _, _, cx| {
                    if m.press.take().is_some() {
                        m.preview.clear();
                        cx.notify();
                        cx.emit(MapEvent::CancelDrag)
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|m, e: &MouseUpEvent, _, cx| {
                    let p = coords(e.position) - m.origin;
                    if let Some(press) = m.press.take() {
                        m.preview.clear();
                        cx.notify();
                        if !press.moved {
                            cx.emit(MapEvent::Click(
                                m.camera.world(p),
                                m.scene.hit(m.camera, p).map(|g| g.id),
                            ))
                        } else if let Some(id) = press.drag {
                            cx.emit(MapEvent::Drop(id, m.camera.world(p)))
                        }
                    }
                }),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |b, _, w, cx| this.update(cx, |m, cx| m.paint(b, w, cx)),
                )
                .size_full(),
            )
    }
}
