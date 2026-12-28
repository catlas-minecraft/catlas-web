//! Cartesian tile maps. All input coordinates are logical pixels relative to the map.
use rstar::{
    AABB, RTree,
    primitives::{GeomWithData, Rectangle},
};
use std::ops::{Add, Mul, RangeInclusive, Sub};
mod cache;
pub use cache::{CacheHeaders, cache_deadline};
#[cfg(target_arch = "wasm32")]
mod widget;
#[cfg(target_arch = "wasm32")]
pub use widget::{Map, template_id};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}
impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    pub fn length(self) -> f64 {
        self.x.hypot(self.y)
    }
    fn array(self) -> [f64; 2] {
        [self.x, self.y]
    }
}
impl Add for Point {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self::new(self.x + b.x, self.y + b.y)
    }
}
impl Sub for Point {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        Self::new(self.x - b.x, self.y - b.y)
    }
}
impl Mul<f64> for Point {
    type Output = Self;
    fn mul(self, k: f64) -> Self {
        Self::new(self.x * k, self.y * k)
    }
}

/// At reference_zoom a projected unit spans one logical pixel.
#[derive(Clone, Copy, Debug)]
pub struct Projection {
    pub origin: Point,
    pub reference_zoom: f64,
    pub y_up: bool,
}
impl Projection {
    pub fn cartesian(reference_zoom: f64) -> Self {
        Self {
            origin: Point::default(),
            reference_zoom,
            y_up: false,
        }
    }
    fn orient(self, p: Point) -> Point {
        if self.y_up { Point::new(p.x, -p.y) } else { p }
    }
    pub fn project(self, p: Point) -> Point {
        self.orient(p - self.origin)
    }
    pub fn unproject(self, p: Point) -> Point {
        self.orient(p) + self.origin
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub center: Point,
    pub zoom: f64,
    pub size: Point,
    pub projection: Projection,
}
impl Camera {
    pub fn new(projection: Projection) -> Self {
        Self {
            projection,
            zoom: projection.reference_zoom,
            center: projection.origin,
            size: Point::default(),
        }
    }
    pub fn scale(self) -> f64 {
        (self.zoom - self.projection.reference_zoom).exp2()
    }
    pub fn screen(self, p: Point) -> Point {
        self.size * 0.5 + self.projection.orient(p - self.center) * self.scale()
    }
    pub fn world(self, p: Point) -> Point {
        self.center + self.projection.orient(p - self.size * 0.5) * (1. / self.scale())
    }
    pub fn pan(&mut self, delta: Point) {
        self.center = self.center - self.projection.orient(delta) * (1. / self.scale())
    }
    pub fn zoom_at(&mut self, anchor: Point, zoom: f64) {
        let before = self.world(anchor);
        self.zoom = zoom;
        self.center = self.center + (before - self.world(anchor))
    }
    pub fn bbox(self) -> [f64; 4] {
        let a = self.world(Point::default());
        let b = self.world(self.size);
        [a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y)]
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Tile {
    pub z: u8,
    pub x: i64,
    pub y: i64,
}
impl Tile {
    /// Containing tile at a coarser zoom, including for negative coordinates.
    pub fn ancestor(self, zoom: u8) -> Option<Self> {
        let mut tile = self;
        while tile.z > zoom {
            tile = tile.parent()?;
        }
        (tile.z == zoom).then_some(tile)
    }
    pub fn parent(self) -> Option<Self> {
        Some(Self {
            z: self.z.checked_sub(1)?,
            x: self.x.div_euclid(2),
            y: self.y.div_euclid(2),
        })
    }
}
#[derive(Clone, Debug)]
pub struct TileLayer {
    pub template: String,
    pub size: u32,
    pub native: RangeInclusive<u8>,
    pub nearest: bool,
}
impl TileLayer {
    pub fn new(template: impl Into<String>) -> Self {
        Self {
            template: template.into(),
            size: 256,
            native: 0..=18,
            nearest: true,
        }
    }
    pub fn tile_size(mut self, size: u32) -> Self {
        assert!(size > 0);
        self.size = size;
        self
    }
    pub fn pixelated(mut self, on: bool) -> Self {
        self.nearest = on;
        self
    }
    pub fn native_zoom_range(mut self, r: RangeInclusive<u8>) -> Self {
        assert!(!r.is_empty());
        self.native = r;
        self
    }
    pub fn url(&self, t: Tile) -> String {
        self.template
            .replace("{z}", &t.z.to_string())
            .replace("{x}", &t.x.to_string())
            .replace("{y}", &t.y.to_string())
    }
    pub fn span(&self, c: Camera, z: u8) -> f64 {
        self.size as f64 * (c.projection.reference_zoom - z as f64).exp2()
    }
    fn tile_zoom(&self, c: Camera) -> u8 {
        (c.zoom.floor() as u8).clamp(*self.native.start(), *self.native.end())
    }
    pub fn tile_at(&self, c: Camera, world: Point) -> Tile {
        let z = self.tile_zoom(c);
        let p = c.projection.project(world) * (1. / self.span(c, z));
        Tile {
            z,
            x: p.x.floor() as i64,
            y: p.y.floor() as i64,
        }
    }
    pub fn visible(&self, c: Camera) -> Vec<Tile> {
        if c.size.x <= 0. || c.size.y <= 0. {
            return vec![];
        }
        let z = self.tile_zoom(c);
        let k = 1. / self.span(c, z);
        let lo = c.projection.project(c.world(Point::default())) * k;
        let hi = c.projection.project(c.world(c.size)) * k;
        let mut out = vec![];
        for y in lo.y.floor() as i64..hi.y.ceil() as i64 {
            for x in lo.x.floor() as i64..hi.x.ceil() as i64 {
                out.push(Tile { z, x, y });
            }
        }
        out
    }
    pub fn rect(&self, c: Camera, t: Tile) -> (Point, Point) {
        let d = self.span(c, t.z);
        let corner = |x, y| c.screen(c.projection.unproject(Point::new(x, y) * d));
        (
            corner(t.x as f64, t.y as f64),
            corner(t.x as f64 + 1., t.y as f64 + 1.),
        )
    }
    pub fn grid(&self, c: Camera) -> Vec<TileGridCell> {
        self.visible(c)
            .into_iter()
            .filter_map(|tile| {
                let d = self.span(c, tile.z);
                let world_a = c
                    .projection
                    .unproject(Point::new(tile.x as f64, tile.y as f64) * d);
                let world_b = c
                    .projection
                    .unproject(Point::new(tile.x as f64 + 1., tile.y as f64 + 1.) * d);
                let world_min = Point::new(world_a.x.min(world_b.x), world_a.y.min(world_b.y));
                let world_max = Point::new(world_a.x.max(world_b.x), world_a.y.max(world_b.y));
                let a = c.screen(world_a);
                let b = c.screen(world_b);
                let min = Point::new(a.x.min(b.x), a.y.min(b.y));
                let max = Point::new(a.x.max(b.x), a.y.max(b.y));
                let visible_min = Point::new(min.x.max(0.), min.y.max(0.));
                let visible_max = Point::new(max.x.min(c.size.x), max.y.min(c.size.y));
                (visible_max.x > visible_min.x && visible_max.y > visible_min.y).then_some(
                    TileGridCell {
                        tile,
                        min,
                        max,
                        visible_min,
                        visible_max,
                        world_min,
                        world_max,
                    },
                )
            })
            .collect()
    }
}
fn format_coord(v: f64) -> String {
    let v = if v == 0. { 0. } else { v };
    if v.fract() == 0. {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TileGridCell {
    pub tile: Tile,
    pub min: Point,
    pub max: Point,
    pub visible_min: Point,
    pub visible_max: Point,
    pub world_min: Point,
    pub world_max: Point,
}
impl TileGridCell {
    pub fn label(&self) -> String {
        format!("{}/{}/{}", self.tile.z, self.tile.x, self.tile.y)
    }
    pub fn world_label(&self) -> String {
        format!(
            "X {}..{}  Z {}..{}",
            format_coord(self.world_min.x),
            format_coord(self.world_max.x),
            format_coord(self.world_min.y),
            format_coord(self.world_max.y),
        )
    }
    pub fn visible_size(&self) -> Point {
        self.visible_max - self.visible_min
    }
}
pub type LayerId = u64;
#[derive(Clone, Debug)]
pub enum Shape {
    Circle(Point, f64),
    Line(Vec<Point>),
    Polygon(Vec<Point>),
}
#[derive(Clone, Debug)]
pub struct Graphic {
    pub id: LayerId,
    pub shape: Shape,
    pub color: u32,
    pub width: f64,
    pub draggable: bool,
    pub interactive: bool,
}
impl Graphic {
    pub fn new(id: LayerId, shape: Shape) -> Self {
        Self {
            id,
            shape,
            color: 0x3388ff,
            width: 3.,
            draggable: false,
            interactive: true,
        }
    }
    pub fn color(mut self, rgb: u32) -> Self {
        self.color = rgb;
        self
    }
    pub fn weight(mut self, width: f64) -> Self {
        self.width = width;
        self
    }
    pub fn draggable(mut self, v: bool) -> Self {
        self.draggable = v;
        self
    }
    pub fn passive(mut self) -> Self {
        self.interactive = false;
        self
    }
    pub fn points(&self) -> &[Point] {
        match &self.shape {
            Shape::Circle(p, _) => std::slice::from_ref(p),
            Shape::Line(ps) | Shape::Polygon(ps) => ps,
        }
    }
    fn radius(&self) -> f64 {
        match self.shape {
            Shape::Circle(_, r) => r,
            _ => self.width / 2.,
        }
    }
    fn contains(&self, p: Point, scale: f64) -> bool {
        let r = (self.radius() + 4.) / scale;
        if let Shape::Circle(c, _) = self.shape {
            return (p - c).length() <= r;
        }
        let mut inside = false;
        let pts = self.points();
        let polygon = matches!(self.shape, Shape::Polygon(_));
        for (a, b) in pts.iter().zip(pts.iter().cycle().skip(1)).take(if polygon {
            pts.len()
        } else {
            pts.len().saturating_sub(1)
        }) {
            let v = *b - *a;
            let d = p - *a;
            let t = ((d.x * v.x + d.y * v.y) / (v.x * v.x + v.y * v.y).max(f64::MIN_POSITIVE))
                .clamp(0., 1.);
            if (d - v * t).length() <= r {
                return true;
            }
            if polygon && (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * v.x / v.y {
                inside = !inside
            }
        }
        inside
    }
}
/// Custom layers append primitives in drawing order. Later primitives win hit tests.
pub trait Layer {
    fn append(self, group: &mut LayerGroup);
}
impl Layer for Graphic {
    fn append(self, g: &mut LayerGroup) {
        g.0.push(self)
    }
}
#[derive(Default)]
pub struct LayerGroup(pub Vec<Graphic>);
impl LayerGroup {
    pub fn add(&mut self, l: impl Layer) {
        l.append(self)
    }
}
impl Layer for LayerGroup {
    fn append(self, g: &mut LayerGroup) {
        g.0.extend(self.0)
    }
}
macro_rules! primitive {
    ($name:ident,$type:ty,$shape:expr) => {
        pub struct $name;
        impl $name {
            pub fn layer(id: LayerId, data: $type) -> Graphic {
                Graphic::new(id, ($shape)(data))
            }
        }
    };
}
primitive!(Marker, Point, |p| Shape::Circle(p, 6.));
primitive!(CircleMarker, (Point, f64), |(p, r)| Shape::Circle(p, r));
primitive!(Polyline, Vec<Point>, Shape::Line);
primitive!(Polygon, Vec<Point>, Shape::Polygon);

#[derive(Default)]
pub struct Scene {
    graphics: Vec<Graphic>,
    index: RTree<GeomWithData<Rectangle<[f64; 2]>, usize>>,
    padding: f64,
}
impl From<LayerGroup> for Scene {
    fn from(group: LayerGroup) -> Self {
        let graphics = group.0;
        let mut boxes = vec![];
        let mut padding: f64 = 0.;
        for (i, g) in graphics.iter().enumerate() {
            if g.points().is_empty() {
                continue;
            }
            padding = padding.max(g.radius() + 4.);
            let mut bounds = AABB::from_point(g.points()[0].array());
            for p in &g.points()[1..] {
                rstar::Envelope::merge(&mut bounds, &AABB::from_point(p.array()));
            }
            boxes.push(GeomWithData::new(Rectangle::from_aabb(bounds), i));
        }
        Self {
            graphics,
            index: RTree::bulk_load(boxes),
            padding,
        }
    }
}
impl Scene {
    /// For large batches, build a LayerGroup and call Scene::from once.
    pub fn add_layer(&mut self, layer: impl Layer) {
        let mut group = LayerGroup(std::mem::take(&mut self.graphics));
        group.add(layer);
        *self = group.into();
    }
    pub fn remove_layer(&mut self, id: LayerId) {
        self.graphics.retain(|item| item.id != id);
        *self = LayerGroup(std::mem::take(&mut self.graphics)).into();
    }
    fn query(&self, c: Camera, low: Point, high: Point) -> Vec<&Graphic> {
        let d = Point::new(self.padding, self.padding);
        let bbox = AABB::from_corners(c.world(low - d).array(), c.world(high + d).array());
        let mut indices = self
            .index
            .locate_in_envelope_intersecting(&bbox)
            .map(|item| item.data)
            .collect::<Vec<_>>();
        indices.sort_unstable();
        indices.into_iter().map(|i| &self.graphics[i]).collect()
    }
    pub fn visible(&self, c: Camera) -> Vec<&Graphic> {
        self.query(c, Point::default(), c.size)
    }
    pub fn hit(&self, c: Camera, p: Point) -> Option<&Graphic> {
        self.query(c, p, p)
            .into_iter()
            .rev()
            .find(|g| g.interactive && g.contains(c.world(p), c.scale()))
    }
}
#[derive(Debug, Clone, Copy)]
pub enum MapEvent {
    CancelDrag,
    ViewChanged(Camera),
    Cursor(Point),
    CursorLeft,
    Click(Point, Option<LayerId>),
    Context(Point, Option<LayerId>),
    Drag(LayerId, Point),
    Drop(LayerId, Point),
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueMapConfig {
    pub url: String,
    #[serde(default)]
    pub map: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct WorldConfig {
    pub version: u32,
    #[serde(default)]
    pub tiles: Option<TileConfig>,
    #[serde(default)]
    pub bluemap: Option<BlueMapConfig>,
}
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TileConfig {
    pub path: String,
    pub size: u32,
    pub min_zoom: u8,
    pub max_zoom: u8,
}
impl WorldConfig {
    pub fn into_layer(self) -> Result<TileLayer, &'static str> {
        let (tiles, _) = self.into_sources()?;
        tiles.ok_or("Missing tile configuration")
    }

    pub fn into_sources(self) -> Result<(Option<TileLayer>, Option<BlueMapConfig>), &'static str> {
        if self.version != 1 {
            return Err("Unsupported world configuration");
        }
        let tiles = match self.tiles {
            Some(t) => {
                if t.size != 512 || t.max_zoom != 17 || t.min_zoom > t.max_zoom {
                    return Err("Unsupported world configuration");
                }
                let mut path = t.path.clone();
                for key in ["{z}", "{x}", "{y}"] {
                    if !path.contains(key) {
                        return Err("Incomplete tile template");
                    }
                    path = path.replace(key, "0");
                }
                if path.contains(['{', '}', '\\'])
                    || path.starts_with("//")
                    || path.contains(char::is_whitespace)
                {
                    return Err("Invalid tile template");
                }
                Some(
                    TileLayer::new(t.path)
                        .tile_size(t.size)
                        .native_zoom_range(t.min_zoom..=t.max_zoom),
                )
            }
            None => None,
        };
        let bluemap = match self.bluemap {
            Some(mut bm) => {
                let url = bm.url.trim();
                if url.is_empty()
                    || url.len() > 2048
                    || url.starts_with("//")
                    || url.contains(['{', '}', '\\'])
                    || url.contains(char::is_whitespace)
                {
                    return Err("Invalid BlueMap URL");
                }
                bm.url = url.to_owned();
                if let Some(map) = bm.map.take() {
                    let trimmed = map.trim();
                    if !trimmed.is_empty() {
                        if trimmed.len() > 128
                            || trimmed.contains(['/', '\\'])
                            || trimmed.contains("..")
                            || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
                        {
                            return Err("Invalid BlueMap map ID");
                        }
                        bm.map = Some(trimmed.to_owned());
                    }
                }
                Some(bm)
            }
            None => None,
        };
        if tiles.is_none() && bluemap.is_none() {
            return Err("World configuration requires tiles or bluemap");
        }
        Ok((tiles, bluemap))
    }
}
