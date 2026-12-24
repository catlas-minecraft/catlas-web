use super::*;
use serde_json::{Value, json};
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Viewport {
    nodes: Vec<Entity>,
    ways: Vec<Entity>,
    way_nodes: Vec<Link>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Link {
    way_id: i64,
    node_id: i64,
    seq: i32,
}
impl Viewport {
    pub fn graph(mut self) -> Graph {
        let mut graph = Graph::default();
        for e in self.nodes.into_iter().chain(self.ways) {
            graph.put(e);
        }
        self.way_nodes.sort_by_key(|l| l.seq);
        for l in self.way_nodes {
            if let Some(w) = graph.0.get_mut(&Id::Way(l.way_id)) {
                w.node_refs.push(l.node_id);
            }
        }
        graph
    }
}
#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct Remap {
    old_id: i64,
    new_id: i64,
    new_version: i32,
}
#[derive(Deserialize, Debug)]
pub struct UploadResult {
    nodes: Vec<Remap>,
    ways: Vec<Remap>,
}
pub struct Change<'a> {
    pub id: Id,
    pub action: &'static str,
    pub before: Option<&'a Entity>,
    pub after: Option<&'a Entity>,
}
impl Editor {
    pub fn changes(&self) -> Vec<Change<'_>> {
        self.base
            .0
            .keys()
            .chain(self.graph.0.keys())
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|id| {
                let before = self.base.0.get(&id);
                let after = self.graph.0.get(&id);
                if before == after {
                    return None;
                }
                let action = if before.is_none() {
                    "create"
                } else if after.is_none() {
                    "delete"
                } else {
                    "modify"
                };
                Some(Change {
                    id,
                    action,
                    before,
                    after,
                })
            })
            .collect()
    }
    pub fn payload(&self) -> Value {
        let group = json!({"nodes":[],"ways":[],"relations":[]});
        let mut out = json!({"create":group,"modify":group,"delete":group});
        for c in self.changes() {
            let mut value = json!({"id":c.id.raw()});
            if let Some(old) = c.before {
                value["expectedVersion"] = json!(old.version)
            }
            if let Some(e) = c.after {
                value["tags"] = json!(e.tags);
                if e.geometry_kind == Kind::Node {
                    value["geom"] = json!(e.geom)
                } else {
                    value["geometryKind"] = json!(e.geometry_kind);
                    value["nodeRefs"] = json!(e.node_refs);
                }
            }
            let key = match c.id {
                Id::Node(_) => "nodes",
                Id::Way(_) => "ways",
            };
            out[c.action][key].as_array_mut().unwrap().push(value);
        }
        out
    }
    /// Call only after the publish request has succeeded.
    pub fn published(&mut self, result: UploadResult) {
        let mut ids = BTreeMap::new();
        for m in result.nodes {
            ids.insert(Id::Node(m.old_id), (Id::Node(m.new_id), m.new_version));
        }
        for m in result.ways {
            ids.insert(Id::Way(m.old_id), (Id::Way(m.new_id), m.new_version));
        }
        let remap = |key: Id| ids.get(&key).map_or(key, |v| v.0);
        let mut graph = Graph::default();
        for (k, mut e) in std::mem::take(&mut self.graph.0) {
            if let Some((id, version)) = ids.get(&k) {
                e.id = id.raw();
                e.version = *version
            }
            for n in &mut e.node_refs {
                *n = remap(Id::Node(*n)).raw();
            }
            graph.put(e);
        }
        *self = Self {
            selected: self.selected.map(remap),
            base: graph.clone(),
            graph,
            ..Default::default()
        };
    }
}
