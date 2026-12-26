use super::*;
use catlas_api_types::{
    ChangesetUploadCreateNode, ChangesetUploadCreateWay, ChangesetUploadDeleteEntity,
    ChangesetUploadModifyNode, ChangesetUploadModifyWay, GeometryKind, Point,
};
pub use catlas_api_types::{
    ChangesetUploadDiffEntry, ChangesetUploadDiffResult, ChangesetUploadRequest, Viewport,
};

impl From<Point3D> for Point {
    fn from(value: Point3D) -> Self {
        Self {
            x: value.x,
            y: value.y,
            z: value.z,
        }
    }
}

impl From<Point> for Point3D {
    fn from(value: Point) -> Self {
        Self {
            x: value.x,
            y: value.y,
            z: value.z,
        }
    }
}

impl From<GeometryKind> for Kind {
    fn from(value: GeometryKind) -> Self {
        match value {
            GeometryKind::Line => Self::Line,
            GeometryKind::Area => Self::Area,
        }
    }
}

fn way_geometry_kind(kind: Kind) -> GeometryKind {
    match kind {
        Kind::Area => GeometryKind::Area,
        Kind::Line | Kind::Node => GeometryKind::Line,
    }
}

pub fn graph_from_viewport(mut viewport: Viewport) -> Graph {
    let mut graph = Graph::default();
    for node in viewport.nodes {
        graph.put(Entity {
            id: node.id,
            version: node.version,
            tags: node.tags,
            geom: node.geom.into(),
            geometry_kind: Kind::Node,
            node_refs: Vec::new(),
        });
    }
    for way in viewport.ways {
        graph.put(Entity {
            id: way.id,
            version: way.version,
            tags: way.tags,
            geom: Point3D::default(),
            geometry_kind: way.geometry_kind.into(),
            node_refs: Vec::new(),
        });
    }
    viewport.way_nodes.sort_by_key(|link| link.seq);
    for link in viewport.way_nodes {
        if let Some(way) = graph.0.get_mut(&Id::Way(link.way_id)) {
            way.node_refs.push(link.node_id);
        }
    }
    graph
}

impl From<Viewport> for Graph {
    fn from(viewport: Viewport) -> Self {
        graph_from_viewport(viewport)
    }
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

    pub fn upload_request(&self) -> ChangesetUploadRequest {
        let mut out = ChangesetUploadRequest::default();
        for change in self.changes() {
            match (change.id, change.before, change.after) {
                (Id::Node(id), None, Some(after)) => {
                    out.create.nodes.push(ChangesetUploadCreateNode {
                        id,
                        geom: after.geom.into(),
                        tags: after.tags.clone(),
                    });
                }
                (Id::Node(id), Some(before), Some(after)) => {
                    out.modify.nodes.push(ChangesetUploadModifyNode {
                        id,
                        expected_version: before.version,
                        geom: after.geom.into(),
                        tags: after.tags.clone(),
                    });
                }
                (Id::Node(id), Some(before), None) => {
                    out.delete.nodes.push(ChangesetUploadDeleteEntity {
                        id,
                        expected_version: before.version,
                    });
                }
                (Id::Way(id), None, Some(after)) => {
                    out.create.ways.push(ChangesetUploadCreateWay {
                        id,
                        geometry_kind: way_geometry_kind(after.geometry_kind),
                        node_refs: after.node_refs.clone(),
                        tags: after.tags.clone(),
                    });
                }
                (Id::Way(id), Some(before), Some(after)) => {
                    out.modify.ways.push(ChangesetUploadModifyWay {
                        id,
                        expected_version: before.version,
                        geometry_kind: way_geometry_kind(after.geometry_kind),
                        node_refs: after.node_refs.clone(),
                        tags: after.tags.clone(),
                    });
                }
                (Id::Way(id), Some(before), None) => {
                    out.delete.ways.push(ChangesetUploadDeleteEntity {
                        id,
                        expected_version: before.version,
                    });
                }
                (_, None, None) => {}
            }
        }
        out
    }

    /// Call only after the publish request has succeeded.
    pub fn published(&mut self, result: ChangesetUploadDiffResult) {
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
