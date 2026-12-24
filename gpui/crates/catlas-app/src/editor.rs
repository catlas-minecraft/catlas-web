use super::*;
const GOLD: u32 = 0xffbc53;
fn position(p: Point3D) -> Point {
    Point::new(p.x, p.z)
}
fn world(p: Point, y: f64) -> Point3D {
    Point3D { x: p.x, y, z: p.y }
}
impl Catlas {
    pub fn layers(&mut self, cx: &mut Context<Self>) {
        if let Some(data) = self.pending_viewport.take() {
            self.editor.rebase(data.graph());
        }
        let graph = self.editor.graph();
        let mut group = LayerGroup::default();
        self.targets.clear();
        let can_drag = self.editor.mode.is_none();
        for kind in [Kind::Area, Kind::Line, Kind::Node] {
            for (id, e) in graph.0.iter().filter(|(_, e)| e.geometry_kind == kind) {
                let selected = Some(*id) == self.editor.selected;
                let key = self.targets.len() as u64;
                self.targets.push(Target::Item(*id));
                let pts = || {
                    e.node_refs
                        .iter()
                        .filter_map(|n| graph.0.get(&Id::Node(*n)).map(|n| position(n.geom)))
                        .collect::<Vec<_>>()
                };
                let graphic = match kind {
                    Kind::Area => Polygon::layer(key, pts()).color(0x66d8ae),
                    Kind::Line => Polyline::layer(key, pts()).color(0x67c4ff),
                    Kind::Node => CircleMarker::layer(
                        key,
                        (
                            position(e.geom),
                            if selected {
                                7.
                            } else if e.tags.is_empty() {
                                3.5
                            } else {
                                5.5
                            },
                        ),
                    )
                    .draggable(can_drag)
                    .color(0xf3f8ff),
                };
                group.add(if selected {
                    graphic.color(GOLD)
                } else {
                    graphic
                });
                if selected && can_drag && kind != Kind::Node {
                    for (i, pair) in pts().windows(2).enumerate() {
                        let mid = (pair[0] + pair[1]) * 0.5;
                        group.add(
                            CircleMarker::layer(self.targets.len() as u64, (mid, 4.))
                                .color(GOLD)
                                .draggable(true),
                        );
                        self.targets.push(Target::Midpoint(*id, i + 1));
                    }
                }
            }
        }
        self.map.update(cx, |m, cx| {
            m.cancel_press();
            m.set_layers(group, cx)
        });
        self.overlay(cx)
    }
    fn overlay(&self, cx: &mut Context<Self>) {
        let mut items = LayerGroup::default();
        let mut pts = vec![];
        for vertex in &self.editor.draft {
            let p = match vertex {
                Vertex::New(p) => position(*p),
                Vertex::Existing(n) => {
                    let Some(e) = self.editor.graph().0.get(&Id::Node(*n)) else {
                        continue;
                    };
                    position(e.geom)
                }
            };
            pts.push(p);
            items.add(Marker::layer(0, p).color(GOLD));
        }
        if !pts.is_empty() {
            pts.push(self.cursor);
            items.add(Polyline::layer(0, pts).color(GOLD))
        }
        self.map.update(cx, |m, cx| {
            m.overlay = items;
            cx.notify()
        })
    }
    fn preview_drag(&self, key: u64, p: Point, cx: &mut Context<Self>) {
        let (moving, inserting) = match self.targets.get(key as usize).copied() {
            Some(Target::Item(Id::Node(n))) => (Some(n), None),
            Some(Target::Midpoint(id, i)) => (None, Some((id, i))),
            _ => return,
        };
        let graph = self.editor.graph();
        let point = |n: i64| {
            if moving == Some(n) {
                Some(p)
            } else {
                graph.0.get(&Id::Node(n)).map(|node| position(node.geom))
            }
        };
        self.map.update(cx, |map, cx| {
            map.preview_drag(
                |g| {
                    if g.id == key {
                        return Some(Shape::Circle(p, 6.));
                    }
                    match *self.targets.get(g.id as usize)? {
                        Target::Item(id @ Id::Way(_)) => {
                            let way = graph.0.get(&id)?;
                            let refs = &way.node_refs;
                            let points = if let Some((owner, index)) = inserting {
                                if owner != id {
                                    return None;
                                }
                                let mut points = refs
                                    .iter()
                                    .copied()
                                    .map(point)
                                    .collect::<Option<Vec<_>>>()?;
                                points.insert(index, p);
                                points
                            } else if refs.contains(&moving?) {
                                refs.iter().copied().filter_map(point).collect()
                            } else {
                                return None;
                            };
                            Some(if way.geometry_kind == Kind::Area {
                                Shape::Polygon(points)
                            } else {
                                Shape::Line(points)
                            })
                        }
                        Target::Midpoint(id, i) => {
                            let refs = &graph.0.get(&id)?.node_refs;
                            let (a, b) = (refs[i - 1], refs[i]);
                            if moving == Some(a) || moving == Some(b) {
                                Some(Shape::Circle((point(a)? + point(b)?) * 0.5, 4.))
                            } else {
                                None
                            }
                        }
                        _ => None,
                    }
                },
                cx,
            );
        });
    }
    fn place(&mut self, target: Option<Target>, p: Point, drag: bool) {
        if self.editor.mode.is_some() {
            if let Some(Target::Item(id)) = target {
                if self.editor.mode == Some(Kind::Node) {
                    self.editor.set_mode(None);
                    self.editor.selected = Some(id);
                    return;
                }
                if matches!(id, Id::Way(_)) {
                    return;
                }
            }
            let vertex = match target {
                Some(Target::Item(Id::Node(id))) => Vertex::Existing(id),
                _ => Vertex::New(world(p, 0.)),
            };
            self.editor.vertex(vertex);
            return;
        }
        match target {
            Some(Target::Midpoint(id, i)) => {
                let refs = &self.editor.graph().0[&id].node_refs;
                if refs
                    .iter()
                    .any(|n| !self.editor.graph().0.contains_key(&Id::Node(*n)))
                {
                    return;
                }
                let y = refs[i - 1..=i]
                    .iter()
                    .map(|n| self.editor.graph().0[&Id::Node(*n)].geom.y)
                    .sum::<f64>()
                    / 2.;
                self.editor.insert(id, i, world(p, y));
            }
            Some(Target::Item(id)) => {
                self.editor.selected = Some(id);
                if drag && let Id::Node(n) = id {
                    let y = self.editor.graph().0[&id].geom.y;
                    self.editor.move_node(n, world(p, y))
                }
            }
            None => self.editor.selected = None,
        }
    }
    pub fn handle_map(&mut self, event: MapEvent, cx: &mut Context<Self>) {
        if let MapEvent::ViewChanged(c) = event {
            self.camera = c;
            self.viewport(cx);
            cx.notify();
            return;
        }
        if self.busy {
            return;
        }
        let target = |i: u64| self.targets.get(i as usize).copied();
        match event {
            MapEvent::ViewChanged(_) => {}
            MapEvent::Cursor(p) => {
                self.cursor = p;
                self.coords.update(cx, |c, cx| {
                    c.0 = p;
                    cx.notify()
                });
                if !self.editor.draft.is_empty() {
                    self.overlay(cx)
                }
                return;
            }
            MapEvent::Drag(i, p) => {
                self.preview_drag(i, p, cx);
                return;
            }
            MapEvent::CancelDrag => {
                if self.pending_viewport.is_some() {
                    self.layers(cx);
                }
            }
            MapEvent::Context(_, hit) => {
                self.hover = hit.and_then(target);
                self.panel = Panel::Inspect
            }
            MapEvent::Click(p, hit) => {
                let resolved = hit.and_then(target);
                self.flush_inspector_drafts(cx);
                self.place(resolved, p, false);
                self.changed(cx)
            }
            MapEvent::Drop(i, p) => {
                let resolved = target(i);
                self.flush_inspector_drafts(cx);
                self.place(resolved, p, true);
                self.changed(cx)
            }
        }
        cx.notify()
    }
    pub fn changed(&mut self, cx: &mut Context<Self>) {
        self.hover = None;
        self.panel = Panel::Inspect;
        self.status.clear();
        self.layers(cx);
        cx.notify()
    }
}
