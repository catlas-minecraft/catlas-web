//! Editor state. Coordinates and server ids stay full precision, including on wasm32.
mod sync;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};
pub use sync::*;

pub type Tags = BTreeMap<String, String>;
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Point3D {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Node,
    Line,
    Area,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Id {
    Node(i64),
    Way(i64),
}
impl Id {
    pub fn raw(self) -> i64 {
        match self {
            Self::Node(i) | Self::Way(i) => i,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Entity {
    pub id: i64,
    pub version: i32,
    pub tags: Tags,
    #[serde(default)]
    pub geom: Point3D,
    #[serde(default)]
    pub geometry_kind: Kind,
    #[serde(default)]
    pub node_refs: Vec<i64>,
}
impl Entity {
    pub fn key(&self) -> Id {
        if self.geometry_kind == Kind::Node {
            Id::Node(self.id)
        } else {
            Id::Way(self.id)
        }
    }
    pub fn feature(&self) -> Option<&'static Feature> {
        match_feature(self.geometry_kind, &self.tags)
    }
    pub fn assign(&mut self, feature: &Feature) {
        if !feature.applies_to.contains(&self.geometry_kind) {
            return;
        }
        for f in FEATURES
            .iter()
            .filter(|f| f.applies_to.contains(&self.geometry_kind))
        {
            for k in f.matcher.tags.keys() {
                self.tags.remove(k);
            }
        }
        self.tags.extend(
            feature
                .editor
                .create
                .as_ref()
                .unwrap_or(&feature.matcher)
                .tags
                .clone(),
        );
    }
    pub fn snap(&self) -> Snap {
        self.feature().and_then(|f| f.editor.snap_policy).unwrap_or(
            if self.geometry_kind == Kind::Area {
                Snap::Integer
            } else {
                Snap::Half
            },
        )
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: String,
    pub display_name: Tags,
}
#[derive(Deserialize)]
pub struct Matcher {
    pub tags: Tags,
    #[serde(default)]
    priority: i32,
}
#[derive(Deserialize)]
pub struct FieldOption {
    pub value: String,
    pub label: Tags,
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldKind {
    #[default]
    Text,
    Select,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    #[serde(rename = "type", default)]
    pub kind: FieldKind,
    #[serde(default)]
    pub options: Vec<FieldOption>,
    pub tag: String,
    #[serde(default)]
    pub label: Tags,
    #[serde(default)]
    pub placeholder: Tags,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub allow_unset: bool,
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub create: Option<Matcher>,
    pub snap_policy: Option<Snap>,
    #[serde(default)]
    pub fields: Vec<Field>,
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewerMeta {
    pub icon: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Feature {
    pub id: String,
    pub display_name: Tags,
    #[serde(default)]
    pub category: String,
    pub applies_to: Vec<Kind>,
    #[serde(rename = "match")]
    pub matcher: Matcher,
    #[serde(default)]
    pub editor: Preset,
    #[serde(default)]
    pub viewer: ViewerMeta,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeatureRegistry {
    #[serde(default = "default_locale")]
    pub default_locale: String,
    #[serde(default)]
    pub categories: Vec<Category>,
    pub features: Vec<Feature>,
}
fn default_locale() -> String {
    "ja".into()
}
pub fn localized_text<'a>(map: &'a Tags, locale: &str, default_locale: &str) -> Option<&'a str> {
    if let Some(v) = map.get(locale) {
        return Some(v.as_str());
    }
    if let Some((base, _)) = locale.split_once(['-', '_'])
        && let Some(v) = map.get(base)
    {
        return Some(v.as_str());
    }
    if let Some(v) = map.get(default_locale) {
        return Some(v.as_str());
    }
    if let Some(v) = map.get("en") {
        return Some(v.as_str());
    }
    map.values().next().map(String::as_str)
}
pub fn match_feature(kind: Kind, tags: &Tags) -> Option<&'static Feature> {
    FEATURES
        .iter()
        .filter(|f| {
            f.applies_to.contains(&kind)
                && f.matcher.tags.iter().all(|(k, v)| tags.get(k) == Some(v))
        })
        .rev()
        .max_by_key(|f| (f.matcher.priority, f.matcher.tags.len()))
}

pub fn parse_hex_color(value: &str) -> Option<u32> {
    let hex = value.trim().strip_prefix('#')?;
    match hex.len() {
        3 => {
            let mut rgb = 0u32;
            for b in hex.bytes() {
                let nibble = (b as char).to_digit(16)?;
                rgb = (rgb << 8) | (nibble << 4) | nibble;
            }
            Some(rgb)
        }
        6 => u32::from_str_radix(hex, 16).ok(),
        _ => None,
    }
}
impl Feature {
    pub fn label(&self, locale: &str) -> &str {
        localized_text(&self.display_name, locale, &REGISTRY.default_locale).unwrap_or(&self.id)
    }
    pub fn primary_tag_summary(&self) -> String {
        self.matcher
            .tags
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(" · ")
    }
    pub fn matches_query(&self, query: &str, category: Option<&Category>) -> bool {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        let has = |s: &str| s.to_lowercase().contains(&q);
        has(&self.id)
            || self.display_name.values().any(|v| has(v))
            || category.is_some_and(|c| has(&c.id) || c.display_name.values().any(|v| has(v)))
            || self
                .matcher
                .tags
                .iter()
                .any(|(k, v)| has(k) || has(v) || has(&format!("{k}={v}")))
    }
}
impl Category {
    pub fn label(&self, locale: &str) -> &str {
        localized_text(&self.display_name, locale, &REGISTRY.default_locale).unwrap_or(&self.id)
    }
}
impl Field {
    pub fn label(&self, locale: &str) -> &str {
        localized_text(&self.label, locale, &REGISTRY.default_locale).unwrap_or(&self.tag)
    }
    pub fn placeholder(&self, locale: &str) -> Option<&str> {
        localized_text(&self.placeholder, locale, &REGISTRY.default_locale)
    }
}
impl FieldOption {
    pub fn label(&self, locale: &str) -> &str {
        localized_text(&self.label, locale, &REGISTRY.default_locale).unwrap_or(&self.value)
    }
}
pub static REGISTRY: LazyLock<FeatureRegistry> = LazyLock::new(|| {
    serde_json::from_str::<FeatureRegistry>(include_str!("../features.json"))
        .expect("feature registry")
});
pub static CATEGORIES: LazyLock<&'static [Category]> = LazyLock::new(|| &REGISTRY.categories);
pub static FEATURES: LazyLock<&'static [Feature]> = LazyLock::new(|| &REGISTRY.features);
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Snap {
    Integer,
    Half,
    Free,
}
impl Snap {
    pub fn point(self, p: Point3D) -> Point3D {
        // Math.round in the Web editor breaks ties toward positive infinity.
        let round = |v: f64| match self {
            Self::Integer => (v + 0.5).floor(),
            Self::Half => (v * 2. + 0.5).floor() / 2.,
            Self::Free => v,
        };
        Point3D {
            x: round(p.x),
            y: round(p.y),
            z: round(p.z),
        }
    }
}
#[derive(Default, Clone, PartialEq, Debug)]
pub struct Graph(pub im::OrdMap<Id, Entity>);
impl Serialize for Graph {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(self.0.values())
    }
}
impl<'de> Deserialize<'de> for Graph {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Self(
            Vec::<Entity>::deserialize(d)?
                .into_iter()
                .map(|e| (e.key(), e))
                .collect(),
        ))
    }
}
impl Graph {
    pub fn parents(&self, id: i64) -> impl Iterator<Item = &Entity> {
        self.0.values().filter(move |e| e.node_refs.contains(&id))
    }
    pub fn put(&mut self, e: Entity) {
        self.0.insert(e.key(), e);
    }
    pub fn delete(&mut self, id: Id) {
        let Some(e) = self.0.remove(&id) else { return };
        match id {
            Id::Way(_) => {
                for n in e.node_refs {
                    if self.parents(n).next().is_none()
                        && self.0.get(&Id::Node(n)).is_some_and(|v| v.tags.is_empty())
                    {
                        self.0.remove(&Id::Node(n));
                    }
                }
            }
            Id::Node(n) => {
                for mut w in self.parents(n).cloned().collect::<Vec<_>>() {
                    let area = w.geometry_kind == Kind::Area;
                    if area {
                        w.node_refs.pop();
                    }
                    w.node_refs.retain(|i| *i != n);
                    if (area && w.node_refs.iter().collect::<BTreeSet<_>>().len() < 3)
                        || w.node_refs.len() < 2
                    {
                        self.0.remove(&w.key());
                    } else {
                        if area {
                            w.node_refs.push(w.node_refs[0]);
                        }
                        self.put(w);
                    }
                }
            }
        }
    }
    fn split_index(&self, way: Id, n: i64) -> Option<usize> {
        let w = self.0.get(&way)?;
        let ids = &w.node_refs;
        let at = ids.iter().position(|v| *v == n)?;
        (w.geometry_kind == Kind::Line
            && at > 0
            && at + 1 < ids.len()
            && !ids[at + 1..].contains(&n))
        .then_some(at)
    }
    pub fn can_split(&self, way: Id, n: i64) -> bool {
        self.split_index(way, n).is_some()
    }
    pub fn split(&mut self, way: Id, n: i64, new_id: i64) {
        if self.0.contains_key(&Id::Way(new_id)) {
            return;
        }
        let Some(at) = self.split_index(way, n) else {
            return;
        };
        let w = self.0.get_mut(&way).unwrap();
        let ids = &w.node_refs;
        let mut other = w.clone();
        other.id = new_id;
        other.version = 0;
        other.node_refs = ids[at..].to_vec();
        w.node_refs.truncate(at + 1);
        self.put(other);
    }
    fn join_order(&self, a: Id, b: Id) -> Option<(bool, bool)> {
        let lhs = self.0.get(&a)?;
        let rhs = self.0.get(&b)?;
        let x = &lhs.node_refs;
        let y = &rhs.node_refs;
        if a == b
            || lhs.geometry_kind != Kind::Line
            || rhs.geometry_kind != Kind::Line
            || x.len() < 2
            || y.len() < 2
        {
            return None;
        }
        let pairs = [
            x.last() == y.first(),
            x.first() == y.last(),
            x.first() == y.first(),
            x.last() == y.last(),
        ];
        if pairs.iter().filter(|v| **v).count() != 1 {
            return None;
        }
        Some((pairs[2] || pairs[3], pairs[1] || pairs[2]))
    }
    pub fn can_join(&self, a: Id, b: Id) -> bool {
        self.join_order(a, b).is_some()
    }
    pub fn join(&mut self, a: Id, b: Id) {
        let Some((reverse, swap)) = self.join_order(a, b) else {
            return;
        };
        let mut lhs = self.0[&a].clone();
        let x = &mut lhs.node_refs;
        let mut y = self.0[&b].node_refs.clone();
        if reverse {
            y.reverse()
        }
        if swap {
            std::mem::swap(x, &mut y)
        }
        x.extend_from_slice(&y[1..]);
        self.put(lhs);
        self.0.remove(&b);
    }
    pub fn validate(&self) -> Vec<(Id, String)> {
        let mut errors = vec![];
        for (id, e) in &self.0 {
            let mut issue = |s: &str| errors.push((*id, s.to_owned()));
            for k in e.tags.keys() {
                if matches!(
                    k.as_str(),
                    "relation_type"
                        | "geometry_kind"
                        | "is_closed"
                        | "version"
                        | "deleted_at"
                        | "changeset_id"
                ) {
                    issue(&format!("Reserved tag: {k}"))
                }
            }
            if let Some(f) = e.feature() {
                for field in &f.editor.fields {
                    if field.required && e.tags.get(&field.tag).is_none_or(String::is_empty) {
                        issue(&format!("Missing {}", field.tag));
                    }
                }
            }
            if e.geometry_kind == Kind::Node {
                if ![e.geom.x, e.geom.y, e.geom.z].iter().all(|v| v.is_finite()) {
                    issue("Invalid coordinates")
                }
            } else {
                let ids = &e.node_refs;
                if ids.iter().any(|i| !self.0.contains_key(&Id::Node(*i))) {
                    issue("Missing node")
                }
                if ids.windows(2).any(|w| w[0] == w[1]) {
                    issue("Duplicate vertex")
                }
                if ids.len() < 2 {
                    issue("Too few vertices")
                }
                if e.geometry_kind == Kind::Area
                    && (ids.first() != ids.last() || ids.iter().collect::<BTreeSet<_>>().len() < 3)
                {
                    issue("Invalid ring")
                }
            }
        }
        errors
    }
}
#[derive(Clone, Copy, Serialize, Deserialize, Debug)]
pub enum Vertex {
    Existing(i64),
    New(Point3D),
}
#[derive(Serialize, Deserialize, Default)]
pub struct Editor {
    pub base: Graph,
    graph: Graph,
    undo: Vec<Graph>,
    redo: Vec<Graph>,
    next: i64,
    pub selected: Option<Id>,
    pub mode: Option<Kind>,
    pub draft: Vec<Vertex>,
    pub preset: Option<usize>,
}
impl Editor {
    pub fn graph(&self) -> &Graph {
        &self.graph
    }
    pub fn dirty(&self) -> bool {
        self.base != self.graph
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn alloc(&mut self) -> i64 {
        self.next -= 1;
        self.next
    }
    pub fn edit(&mut self, apply: impl FnOnce(&mut Graph)) {
        let mut g = self.graph.clone();
        apply(&mut g);
        if g != self.graph {
            self.redo.clear();
            self.undo.push(std::mem::replace(&mut self.graph, g));
        }
        self.repair()
    }
    fn repair(&mut self) {
        self.selected = self.selected.filter(|k| self.graph.0.contains_key(k));
    }
    pub fn undo(&mut self) {
        if let Some(g) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.graph, g));
            self.repair()
        }
    }
    pub fn redo(&mut self) {
        if let Some(g) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.graph, g));
            self.repair()
        }
    }
    pub fn rebase(&mut self, incoming: Graph) {
        for (id, e) in incoming.0 {
            let old = self.base.0.get(&id);
            // Keep the original expectedVersion for local edits, including deletions.
            if old == Some(&e) || self.graph.0.get(&id) != old {
                continue;
            }
            for graph in self
                .undo
                .iter_mut()
                .chain(&mut self.redo)
                .chain([&mut self.graph])
            {
                if graph.0.get(&id) == old {
                    graph.put(e.clone())
                }
            }
            self.base.put(e);
        }
    }
    pub fn set_mode(&mut self, m: Option<Kind>) {
        self.mode = m;
        self.draft.clear();
        self.preset = None;
        self.selected = None;
    }
    fn draw_entity(&self, kind: Kind) -> Entity {
        let mut entity = Entity {
            geometry_kind: kind,
            ..Default::default()
        };
        if let Some(f) = self.preset.and_then(|i| FEATURES.get(i)) {
            entity.assign(f)
        }
        entity
    }
    pub fn draw_snap(&self) -> Option<Snap> {
        self.mode.map(|kind| self.draw_entity(kind).snap())
    }
    // Keep raw clicks in the draft so switching presets never rounds twice.
    pub fn vertex_point(&self, vertex: Vertex, snap: Snap) -> Option<Point3D> {
        match vertex {
            Vertex::New(p) => Some(snap.point(p)),
            Vertex::Existing(id) => self.graph.0.get(&Id::Node(id)).map(|n| n.geom),
        }
    }
    pub fn vertex(&mut self, v: Vertex) {
        let Some(snap) = self.draw_snap() else { return };
        let Some(p) = self.vertex_point(v, snap) else {
            return;
        };
        let same = |other: &Vertex| {
            self.vertex_point(*other, snap)
                .is_some_and(|q| p.x == q.x && p.z == q.z)
        };
        if self.draft.last().is_some_and(same) {
            if self.mode == Some(Kind::Line) {
                self.finish()
            }
            return;
        }
        if self.mode == Some(Kind::Area) && self.draft.first().is_some_and(same) {
            self.finish();
            return;
        }
        self.draft.push(v);
        if self.mode == Some(Kind::Node) {
            self.finish()
        }
    }
    pub fn finish(&mut self) {
        let Some(kind) = self.mode else { return };
        if self.draft.len()
            < match kind {
                Kind::Node => 1,
                Kind::Line => 2,
                Kind::Area => 3,
            }
        {
            return;
        }
        if self
            .draft
            .iter()
            .any(|v| matches!(v,Vertex::Existing(id) if !self.graph.0.contains_key(&Id::Node(*id))))
        {
            return;
        }
        let mut entity = self.draw_entity(kind);
        let snap = entity.snap();
        let mut nodes = vec![];
        for v in std::mem::take(&mut self.draft) {
            let id = match v {
                Vertex::Existing(id) => id,
                Vertex::New(p) => {
                    let id = self.alloc();
                    nodes.push(Entity {
                        id,
                        geom: snap.point(p),
                        ..Default::default()
                    });
                    id
                }
            };
            entity.node_refs.push(id);
        }
        if kind == Kind::Node {
            if let Some(mut n) = nodes.pop() {
                n.tags = entity.tags;
                entity = n
            } else {
                let id = entity.node_refs[0];
                self.set_mode(None);
                self.selected = Some(Id::Node(id));
                return;
            }
        } else {
            entity.id = self.alloc();
            if kind == Kind::Area && entity.node_refs.first() != entity.node_refs.last() {
                entity.node_refs.push(entity.node_refs[0]);
            }
        }
        let id = entity.key();
        self.edit(|g| {
            for n in nodes {
                g.put(n)
            }
            g.put(entity)
        });
        self.set_mode(None);
        self.selected = Some(id);
    }
    pub fn drag_snap(&self, id: Id) -> Option<Snap> {
        let entity = self.graph.0.get(&id)?;
        Some(match id {
            Id::Node(n) => self
                .graph
                .parents(n)
                .map(Entity::snap)
                .min()
                .unwrap_or_else(|| entity.snap()),
            Id::Way(_) => entity.snap(),
        })
    }
    pub fn move_node(&mut self, id: i64, p: Point3D) {
        let Some(policy) = self.drag_snap(Id::Node(id)) else {
            return;
        };
        let mut n = self.graph.0[&Id::Node(id)].clone();
        n.geom = policy.point(p);
        n.geom.y = p.y;
        self.edit(|g| g.put(n));
    }
    pub fn insert(&mut self, way: Id, index: usize, p: Point3D) {
        let Some(w) = self.graph.0.get(&way) else {
            return;
        };
        if index == 0 || index >= w.node_refs.len() {
            return;
        }
        let Some(policy) = self.drag_snap(way) else {
            return;
        };
        let geom = policy.point(p);
        let id = self.alloc();
        self.edit(|g| {
            g.put(Entity {
                id,
                geom,
                ..Default::default()
            });
            g.0.get_mut(&way).unwrap().node_refs.insert(index, id)
        });
        self.selected = Some(Id::Node(id));
    }
}

mod snapshot;
pub use snapshot::EditorSnapshot;
