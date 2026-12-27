use super::*;
use crate::{
    api::client,
    history_graph::{Change, Snapshot, changes},
    ui::{button, col, label, row},
};
use catlas_api_client::HistoryEntry;
use gpui::{Div, div, rgb};

const ADDED: u32 = 0x31db85;
const DELETED: u32 = 0xff5264;
const MODIFIED: u32 = 0xff8b22;
const PREVIOUS: u32 = 0xffd6a1;

#[derive(Default)]
pub(super) struct History {
    generation: u64,
    pub(super) entries: Vec<HistoryEntry>,
    more: bool,
    loading: bool,
    error: Option<String>,
    pub(super) detail: Option<i64>,
    items: Vec<Change>,
    selected: Option<usize>,
    side: Option<bool>,
}

impl History {
    pub fn scroll_id(&self) -> &'static str {
        match (self.detail, self.selected) {
            (_, Some(_)) => "history-feature",
            (Some(_), _) => "history-changes",
            _ => "history-list",
        }
    }
    pub fn reset(&mut self) {
        *self = Self {
            generation: self.generation + 1,
            ..Self::default()
        };
    }
    fn start(&mut self) -> u64 {
        self.generation += 1;
        self.loading = true;
        self.error = None;
        self.generation
    }
    fn visible(&self) -> impl Iterator<Item = (usize, &Change)> {
        self.items
            .iter()
            .enumerate()
            .filter(|(i, _)| self.selected.is_none_or(|s| s == *i))
    }
}

fn point(p: &catlas_api_client::Point) -> Point {
    Point::new(p.x, p.z)
}

impl Catlas {
    pub fn changesets(&mut self, cx: &mut Context<Self>) {
        self.cursor = None;
        self.panel = Panel::History;
        self.history.reset();
        self.layers(cx);
        self.more_history(cx);
    }

    fn more_history(&mut self, cx: &mut Context<Self>) {
        let slug = self.slug.clone();
        let before = self.history.entries.last().map(|h| h.id);
        let generation = self.history.start();
        cx.spawn(async move |this, cx| {
            let data = client().history(&slug, before).await;
            let _ = this.update(cx, |s, cx| {
                let h = &mut s.history;
                if h.generation != generation || s.panel != Panel::History {
                    return;
                }
                h.loading = false;
                match data {
                    Ok(list) => {
                        h.more = list.len() == 50;
                        h.entries.extend(list);
                    }
                    Err(e) => h.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach()
    }

    fn open_history(&mut self, id: i64, cx: &mut Context<Self>) {
        let slug = self.slug.clone();
        self.history.detail = Some(id);
        let generation = self.history.start();
        self.layers(cx);
        cx.spawn(async move |this, cx| {
            let data = client().changeset_diff(&slug, id).await;
            let _ = this.update(cx, |s, cx| {
                if s.history.generation != generation || s.panel != Panel::History {
                    return;
                }
                s.history.loading = false;
                match data {
                    Ok(rows) => {
                        s.history.items = changes(&rows);
                        s.select_history(None, cx);
                    }
                    Err(e) => s.history.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach()
    }

    pub fn select_history(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        self.history.selected = index;
        self.history.side = None;
        self.fit_history(cx);
        self.layers(cx);
        cx.notify();
    }

    fn fit_history(&self, cx: &mut Context<Self>) {
        let mut points = self
            .history
            .visible()
            .flat_map(|(_, c)| [&c.before, &c.after])
            .flatten()
            .flat_map(|s| s.paths.iter().flatten())
            .map(point);
        if let Some(first) = points.next() {
            let (min, max) = points.fold((first, first), |(lo, hi), p| {
                (
                    Point::new(lo.x.min(p.x), lo.y.min(p.y)),
                    Point::new(hi.x.max(p.x), hi.y.max(p.y)),
                )
            });
            let size = self.camera.size;
            let scale = ((size.x * 0.78) / (max.x - min.x).max(1.))
                .min((size.y * 0.78) / (max.y - min.y).max(1.));
            let zoom = self.camera.projection.reference_zoom + scale.log2();
            self.map
                .update(cx, |m, cx| m.set_view((min + max) * 0.5, zoom, cx));
        }
    }

    pub fn history_back(&mut self, cx: &mut Context<Self>) {
        if self.history.selected.is_some() {
            self.select_history(None, cx);
        } else if self.history.detail.take().is_some() {
            self.history.generation += 1;
            self.history.loading = false;
            self.history.error = None;
            self.history.items.clear();
            self.history.side = None;
            self.layers(cx);
            self.viewport(cx);
        } else {
            self.leave_history(cx);
        }
        cx.notify();
    }

    pub fn leave_history(&mut self, cx: &mut Context<Self>) {
        self.panel = Panel::Inspect;
        self.history.reset();
        self.layers(cx);
        self.viewport(cx);
        cx.notify();
    }

    pub fn history_layers(&self, cx: &mut Context<Self>) {
        let mut group = LayerGroup::default();
        for after in [false, true] {
            if self.history.side.is_some_and(|s| s != after) {
                continue;
            }
            for (i, c) in self.history.visible() {
                let Some(s) = (if after { &c.after } else { &c.before }) else {
                    continue;
                };
                let color = match (&c.before, &c.after, after) {
                    (None, _, _) => ADDED,
                    (_, None, _) => DELETED,
                    (_, _, false) => PREVIOUS,
                    _ => MODIFIED,
                };
                let key = i as u64;
                for path in &s.paths {
                    let layer =
                        if path.len() == 1 {
                            CircleMarker::layer(key, (point(&path[0]), if after { 6. } else { 9. }))
                        } else {
                            Polyline::layer(key, path.iter().map(point).collect())
                                .weight(if after { 4. } else { 8. })
                        };
                    group.add(layer.color(color));
                }
            }
        }
        // Points remain clickable above their parent outlines.
        group.0.sort_by_key(|g| g.points().len() == 1);
        self.map.update(cx, |m, cx| {
            m.cancel_press();
            m.overlay = LayerGroup::default();
            m.set_layers(group, cx)
        });
    }

    pub fn history_panel(&self, cx: &mut Context<Self>) -> Div {
        let h = &self.history;
        let t = self.theme();
        let mut body = col();
        if let Some(id) = h.detail {
            body = body.child(button(cx, t, "Back to list", false, |s, cx| {
                s.history.selected = None;
                s.history_back(cx);
            }));
            if let Some(entry) = h.entries.iter().find(|e| e.id == id) {
                body = body
                    .child(format!("#{} · {}", id, entry.editor))
                    .child(entry.comment.clone().unwrap_or_default());
                if !entry.ordered {
                    body = body.child("Legacy history · Only direct edits are listed. Some coordinates may be unavailable.");
                }
            }
            if !h.items.is_empty() {
                let mut legend = row().flex_wrap();
                for (text, color) in [
                    ("+ Added", ADDED),
                    ("~ Modified", MODIFIED),
                    ("- Deleted", DELETED),
                    ("Before", PREVIOUS),
                ] {
                    legend = legend.child(
                        row()
                            .gap_1()
                            .child(div().size_2().rounded_full().bg(rgb(color)))
                            .child(label(t, text)),
                    );
                }
                body = body.child(legend);
                let mut controls = row().flex_wrap();
                for (title, side) in [
                    ("Both", None),
                    ("Before", Some(false)),
                    ("After", Some(true)),
                ] {
                    controls =
                        controls.child(button(cx, t, title, h.side == side, move |s, cx| {
                            s.history.side = side;
                            s.layers(cx);
                        }));
                }
                body = body.child(controls);
                if h.selected.is_some() {
                    body = body.child(button(cx, t, "All features", false, Self::history_back));
                }
                for (i, c) in h.visible() {
                    let e = c.entity();
                    let title = format!("{} {} #{}", c.action(), e.kind, e.id);
                    body = body.child(button(cx, t, title, h.selected == Some(i), move |s, cx| {
                        s.select_history(Some(i), cx)
                    }));
                    if h.selected.is_some() {
                        for (name, side, other) in [
                            ("Before", &c.before, &c.after),
                            ("After", &c.after, &c.before),
                        ] {
                            body =
                                body.child(self.snapshot_card(name, side.as_ref(), other.as_ref()));
                        }
                    }
                }
            } else if !h.loading && h.error.is_none() {
                body = body.child("No feature changes");
            }
        } else {
            for entry in &h.entries {
                let id = entry.id;
                body = body.child(
                    col()
                        .flex_none()
                        .p_2()
                        .rounded_md()
                        .bg(rgb(t.control))
                        .child(button(
                            cx,
                            t,
                            format!("View #{}", id),
                            false,
                            move |s, cx| s.open_history(id, cx),
                        ))
                        .child(entry.editor.clone())
                        .child(label(
                            t,
                            entry.published_at.format("%Y-%m-%d %H:%M UTC").to_string(),
                        ))
                        .child(
                            entry
                                .comment
                                .clone()
                                .filter(|s| !s.trim().is_empty())
                                .unwrap_or_else(|| "No comment".into()),
                        )
                        .child(label(
                            t,
                            format!(
                                "+{} added · ~{} modified · -{} deleted",
                                entry.added, entry.modified, entry.deleted
                            ),
                        )),
                );
            }
            if !h.loading && h.error.is_none() {
                if h.more {
                    body = body.child(button(cx, t, "Load older", false, Self::more_history));
                } else if h.entries.is_empty() {
                    body = body.child("No published changesets");
                }
            }
        }
        if h.loading {
            body = body.child("Loading…");
        }
        if let Some(error) = &h.error {
            body = body
                .child(error.clone())
                .child(button(cx, t, "Retry", false, |s, cx| {
                    if let Some(id) = s.history.detail {
                        s.open_history(id, cx)
                    } else {
                        s.more_history(cx)
                    }
                }));
        }
        body
    }

    fn snapshot_card(&self, title: &str, side: Option<&Snapshot>, other: Option<&Snapshot>) -> Div {
        let t = self.theme();
        let mut card = col()
            .flex_none()
            .p_2()
            .rounded_md()
            .bg(rgb(t.control))
            .child(label(t, title.to_owned()));
        let Some(s) = side else {
            return card.child("Not present");
        };
        let e = &s.entity;
        card = card.child(format!(
            "{} v{}",
            e.shape.as_deref().unwrap_or(&e.kind),
            e.version
        ));
        if e.tags.is_empty() {
            card = card.child("No tags");
        }
        for (k, v) in &e.tags {
            let changed = other.is_none_or(|o| o.entity.tags.get(k) != Some(v));
            let mark = if !changed {
                ""
            } else if e.after {
                "+ "
            } else {
                "- "
            };
            card = card.child(
                div()
                    .when(changed, |d| d.text_color(rgb(t.accent)))
                    .child(format!("{mark}{k} = {v}")),
            );
        }
        for m in &e.members {
            card = card.child(format!(
                "{} #{} {}",
                m.member_type,
                m.member_id,
                m.role.as_deref().unwrap_or_default()
            ));
        }
        if s.incomplete {
            card = card.child("Incomplete historical geometry");
        }
        for (i, path) in s.paths.iter().enumerate() {
            card = card.child(label(t, "X / Y / Z"));
            for (j, p) in path.iter().enumerate() {
                let changed = other
                    .and_then(|o| o.paths.get(i))
                    .and_then(|line| line.get(j))
                    != Some(p);
                let mark = if !changed {
                    ""
                } else if e.after {
                    "+ "
                } else {
                    "- "
                };
                card = card.child(
                    div()
                        .text_xs()
                        .when(changed, |d| d.text_color(rgb(t.accent)))
                        .child(format!("{mark}{} / {} / {}", p.x, p.y, p.z)),
                );
            }
        }
        card
    }
}
