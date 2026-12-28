use super::*;
const GOLD: u32 = 0xffbc53;
fn position(p: Point3D) -> Point {
    Point::new(p.x, p.z)
}
fn world(p: Point, y: f64) -> Point3D {
    Point3D { x: p.x, y, z: p.y }
}
enum Placement {
    Add(Vertex, Point),
    Close(Point),
    Select(Id),
    Blocked,
}

impl Catlas {
    pub fn layers(&mut self, cx: &mut Context<Self>) {
        if let Some(data) = self.pending_viewport.take() {
            self.shared.editor.rebase(catlas_core::Graph::from(data));
        }
        if self.shared.panel == Panel::History && self.history.detail.is_some() {
            self.targets.clear();
            self.history_layers(cx);
            return;
        }
        let graph = self.shared.editor.graph();
        let mut group = LayerGroup::default();
        self.drag_snap = None;
        self.targets.clear();
        let editing = self.shared.user.is_some() && self.shared.panel != Panel::History;
        let can_drag = editing && self.shared.editor.mode.is_none();
        for kind in [Kind::Area, Kind::Line, Kind::Node] {
            for (id, e) in graph.0.iter().filter(|(_, e)| e.geometry_kind == kind) {
                if !editing && kind == Kind::Node && e.tags.is_empty() {
                    continue;
                }
                let selected = Some(*id) == self.shared.editor.selected;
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
                group.add(if !editing {
                    graphic.passive()
                } else if selected {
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
        self.shared.map.update(cx, |m, cx| {
            m.cancel_press();
            m.set_layers(group, cx)
        });
        if self.shared.panel == Panel::History {
            self.targets.clear();
            self.shared
                .map
                .update(cx, |m, _| m.overlay = LayerGroup::default());
        } else {
            self.overlay(cx)
        }
        self.sync_bluemap_overlay(cx);
    }

    pub(crate) fn sync_bluemap_overlay(&self, cx: &mut Context<Self>) {
        use catlas_bluemap::{Area3D, BlueMapOverlay, Line3D, Marker3D, Vec3};
        let graph = self.shared.editor.graph();
        let mut overlay = BlueMapOverlay::default();
        for (idx, target) in self.targets.iter().enumerate() {
            let Target::Item(id) = *target else {
                continue;
            };
            let Some(e) = graph.0.get(&id) else {
                continue;
            };
            let selected = Some(id) == self.shared.editor.selected;
            let label = e
                .tags
                .get("name")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .or_else(|| {
                    e.feature()
                        .and_then(|f| {
                            f.display_name
                                .get(&self.shared.locale)
                                .or_else(|| f.display_name.values().next())
                        })
                        .cloned()
                });
            let custom_color = e
                .tags
                .get("colour")
                .and_then(|c| catlas_core::parse_hex_color(c));
            match e.geometry_kind {
                Kind::Node => {
                    let color = if selected {
                        GOLD
                    } else if let Some(c) = custom_color {
                        c
                    } else {
                        match e.feature().map(|f| f.category.as_str()) {
                            Some("transport") => 0x67c4ff,
                            Some("portal") => 0xc084fc,
                            Some("place") => 0x6ee5ba,
                            Some("facility") => 0xfbbf24,
                            _ => 0xf3f8ff,
                        }
                    };
                    overlay.markers.push(Marker3D {
                        id: idx as u64,
                        pos: Vec3::new(e.geom.x, e.geom.y, e.geom.z),
                        snap_when_zero: true,
                        color,
                        label,
                        category: e.feature().map(|f| f.category.clone()),
                        selected,
                    });
                }
                Kind::Line => {
                    let points: Vec<Vec3> = e
                        .node_refs
                        .iter()
                        .filter_map(|n| graph.0.get(&Id::Node(*n)))
                        .map(|n| Vec3::new(n.geom.x, n.geom.y, n.geom.z))
                        .collect();
                    if points.len() >= 2 {
                        overlay.lines.push(Line3D {
                            id: idx as u64,
                            points,
                            snap_when_zero: true,
                            color: if selected {
                                GOLD
                            } else {
                                custom_color.unwrap_or(0x67c4ff)
                            },
                            width: if selected { 5.0 } else { 3.5 },
                            label,
                            selected,
                        });
                    }
                }
                Kind::Area => {
                    let ring: Vec<Vec3> = e
                        .node_refs
                        .iter()
                        .filter_map(|n| graph.0.get(&Id::Node(*n)))
                        .map(|n| Vec3::new(n.geom.x, n.geom.y, n.geom.z))
                        .collect();
                    if ring.len() >= 3 {
                        overlay.areas.push(Area3D {
                            id: idx as u64,
                            ring,
                            snap_when_zero: true,
                            color: if selected {
                                GOLD
                            } else {
                                custom_color.unwrap_or(0x66d8ae)
                            },
                            label,
                            selected,
                        });
                    }
                }
            }
        }
        self.shared
            .bluemap
            .update(cx, |view, cx| view.set_overlay(overlay, cx));
    }

    pub(crate) fn handle_bluemap(
        &mut self,
        event: BlueMapEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            BlueMapEvent::ViewChanged(cam3d) => {
                if !self.shared.view_mode.is_bluemap() {
                    return;
                }
                let (center, zoom) =
                    cam3d.to_2d_center_and_zoom(self.shared.camera.projection.reference_zoom);
                self.shared.camera.center = center;
                self.shared.camera.zoom = zoom.clamp(0.0, 22.0);
                self.shared.camera.size = Point::new(cam3d.size.0, cam3d.size.1);
                self.sync_view_url(cx);
                self.viewport(cx);
                cx.notify();
            }
            BlueMapEvent::Cursor(pos) => {
                if let Some(p) = pos {
                    self.coords.update(cx, |c, cx| {
                        c.pos = Point::new(p.x, p.z);
                        c.y = Some(p.y);
                        cx.notify();
                    });
                }
            }
            BlueMapEvent::CursorLeft => {}
            BlueMapEvent::ContextMenu(position, block, hit) => {
                self.open_bluemap_menu(position, block, hit, window, cx);
            }
            BlueMapEvent::Click(_, hit) => {
                if self.shared.busy || self.drafts.picker {
                    return;
                }
                let selected = hit
                    .and_then(|i| self.targets.get(i as usize))
                    .map(|t| match *t {
                        Target::Item(id) | Target::Midpoint(id, _) => id,
                    });
                self.shared.editor.selected = selected;
                if selected.is_some() {
                    self.shared.panel = Panel::Inspect;
                    self.show_sidebar = Some(true);
                }
                self.sync_bluemap_overlay(cx);
                cx.notify();
            }
            BlueMapEvent::Status(msg) => {
                self.bluemap_status = msg;
                cx.notify();
            }
        }
    }
    fn placement(&self, p: Point, target: Option<Target>, snap: catlas_core::Snap) -> Placement {
        let editor = &self.shared.editor;
        let start = editor
            .draft
            .first()
            .filter(|_| editor.mode == Some(Kind::Area))
            .and_then(|&v| editor.vertex_point(v, snap))
            .map(position);
        if let Some(start) = start
            && (p - start).length() * self.shared.camera.scale() <= 10.
        {
            return if editor.draft.len() >= 3 {
                Placement::Close(start)
            } else {
                Placement::Blocked
            };
        }
        if let Some(Target::Item(id)) = target {
            if editor.mode == Some(Kind::Node) {
                return Placement::Select(id);
            }
            return match id {
                Id::Node(n) => {
                    Placement::Add(Vertex::Existing(n), position(editor.graph().0[&id].geom))
                }
                Id::Way(_) => Placement::Blocked,
            };
        }
        let raw = world(p, 0.);
        let point = position(snap.point(raw));
        // At high zoom a grid cell can extend past the start marker's hit radius.
        if start == Some(point) {
            return Placement::Blocked;
        }
        Placement::Add(Vertex::New(raw), point)
    }

    fn overlay(&self, cx: &mut Context<Self>) {
        let mut items = LayerGroup::default();
        let cursor = self
            .shared
            .cursor
            .map(|pixel| self.shared.camera.world(pixel));
        let mut coords = cursor;
        if let Some(snap) = self.shared.editor.draw_snap() {
            let mut pts: Vec<_> = self
                .shared
                .editor
                .draft
                .iter()
                .filter_map(|&v| self.shared.editor.vertex_point(v, snap).map(position))
                .collect();
            for &p in &pts {
                items.add(Marker::layer(0, p).color(GOLD));
            }
            if let Some(pixel) = self.shared.cursor {
                let map = self.shared.map.read(cx);
                let target = map
                    .scene
                    .hit(self.shared.camera, pixel)
                    .and_then(|g| self.targets.get(g.id as usize))
                    .copied();
                let preview = match self.placement(self.shared.camera.world(pixel), target, snap) {
                    Placement::Add(_, p) => Some((p, 5.)),
                    Placement::Close(p) => Some((p, 9.)),
                    Placement::Select(id @ Id::Node(_)) => {
                        Some((position(self.shared.editor.graph().0[&id].geom), 7.))
                    }
                    _ => None,
                };
                if let Some((p, r)) = preview {
                    coords = Some(p);
                    if pts.last() != Some(&p) {
                        pts.push(p);
                    }
                    items.add(CircleMarker::layer(0, (p, r)).color(GOLD));
                }
            }
            if pts.len() >= 2 {
                items.add(Polyline::layer(0, pts).color(GOLD));
            }
        }
        if let Some(p) = coords {
            self.coords.update(cx, |c, cx| {
                c.pos = p;
                c.y = None;
                cx.notify()
            });
        }
        self.shared.map.update(cx, |m, cx| {
            m.overlay = items;
            cx.notify()
        })
    }
    fn preview_drag(&mut self, key: u64, p: Point, cx: &mut Context<Self>) {
        let (owner, moving, inserting) = match self.targets.get(key as usize).copied() {
            Some(Target::Item(id @ Id::Node(n))) => (id, Some(n), None),
            Some(Target::Midpoint(id, i)) => (id, None, Some((id, i))),
            _ => return,
        };
        // Finding every parent of a shared vertex only needs to happen once per drag.
        let Some(snap) = self
            .drag_snap
            .or_else(|| self.shared.editor.drag_snap(owner))
        else {
            return;
        };
        self.drag_snap = Some(snap);
        let p = position(snap.point(world(p, 0.)));
        self.coords.update(cx, |c, cx| {
            c.pos = p;
            c.y = None;
            cx.notify()
        });
        let graph = self.shared.editor.graph();
        let point = |n: i64| {
            if moving == Some(n) {
                Some(p)
            } else {
                graph.0.get(&Id::Node(n)).map(|node| position(node.geom))
            }
        };
        self.shared.map.update(cx, |map, cx| {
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
        if let Some(snap) = self.shared.editor.draw_snap() {
            match self.placement(p, target, snap) {
                Placement::Add(v, _) => self.shared.editor.vertex(v),
                Placement::Close(_) => self.shared.editor.finish(),
                Placement::Select(id) => {
                    self.shared.editor.set_mode(None);
                    self.shared.editor.selected = Some(id);
                }
                Placement::Blocked => {}
            }
            return;
        }
        match target {
            Some(Target::Midpoint(id, i)) => {
                let refs = &self.shared.editor.graph().0[&id].node_refs;
                if refs
                    .iter()
                    .any(|n| !self.shared.editor.graph().0.contains_key(&Id::Node(*n)))
                {
                    return;
                }
                let y = refs[i - 1..=i]
                    .iter()
                    .map(|n| self.shared.editor.graph().0[&Id::Node(*n)].geom.y)
                    .sum::<f64>()
                    / 2.;
                self.shared.editor.insert(id, i, world(p, y));
            }
            Some(Target::Item(id)) => {
                self.shared.editor.selected = Some(id);
                if drag && let Id::Node(n) = id {
                    let y = self.shared.editor.graph().0[&id].geom.y;
                    self.shared.editor.move_node(n, world(p, y))
                }
            }
            None => self.shared.editor.selected = None,
        }
    }
    pub fn handle_map(&mut self, event: MapEvent, cx: &mut Context<Self>) {
        if let MapEvent::ViewChanged(c) = event {
            self.shared.camera = c;
            self.sync_view_url(cx);
            if self.drafts.saved {
                self.schedule_draft(cx);
            }
            if self.shared.panel == Panel::History && self.history.detail.is_some() {
                cx.notify();
                return;
            }
            if self.shared.panel != Panel::History && self.shared.editor.mode.is_some() {
                self.overlay(cx);
            }
            self.viewport(cx);
            cx.notify();
            return;
        }
        if self.shared.busy || self.drafts.picker {
            return;
        }
        if self.shared.panel == Panel::History {
            match event {
                MapEvent::Click(_, Some(i)) if self.history.detail.is_some() => {
                    self.select_history(Some(i as usize), cx)
                }
                MapEvent::Cursor(p) => self.coords.update(cx, |c, cx| {
                    c.pos = p;
                    c.y = None;
                    cx.notify()
                }),
                _ => {}
            }
            return;
        }
        let target = |i: u64| self.targets.get(i as usize).copied();
        match event {
            MapEvent::ViewChanged(_) => {}
            MapEvent::Cursor(p) => {
                self.shared.cursor = Some(self.shared.camera.screen(p));
                if self.shared.editor.mode.is_some() {
                    self.overlay(cx);
                } else if self.drag_snap.is_none() {
                    self.coords.update(cx, |c, cx| {
                        c.pos = p;
                        c.y = None;
                        cx.notify()
                    });
                }
                return;
            }
            MapEvent::CursorLeft => {
                self.shared.cursor = None;
                if self.shared.editor.mode.is_some() {
                    self.overlay(cx);
                }
                return;
            }
            _ if self.shared.user.is_none() => return,
            MapEvent::Drag(i, p) => {
                self.preview_drag(i, p, cx);
                return;
            }
            MapEvent::CancelDrag => {
                self.drag_snap = None;
                if self.pending_viewport.is_some() {
                    self.layers(cx);
                }
            }
            MapEvent::Context(..) => return,
            MapEvent::Click(p, hit) => {
                self.shared.cursor = Some(self.shared.camera.screen(p));
                let resolved = hit.and_then(target);
                self.flush_inspector_drafts(cx);
                self.place(resolved, p, false);
                self.changed(cx)
            }
            MapEvent::Drop(i, p) => {
                self.shared.cursor = Some(self.shared.camera.screen(p));
                let resolved = target(i);
                self.flush_inspector_drafts(cx);
                self.place(resolved, p, true);
                self.changed(cx)
            }
        }
        cx.notify()
    }
    pub fn changed(&mut self, cx: &mut Context<Self>) {
        self.schedule_draft(cx);
        self.shared.panel = Panel::Inspect;
        self.review.publish_error = None;
        self.shared.status.clear();
        self.layers(cx);
        cx.notify()
    }
}
