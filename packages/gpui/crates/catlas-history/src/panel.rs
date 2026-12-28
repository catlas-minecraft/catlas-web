use crate::history_graph::{Change, Snapshot, changes};
use catlas_api_client::{HistoryEntity, HistoryEntry, Point as ApiPoint, RelationMember};
use catlas_core::{Kind, match_feature, parse_hex_color};
use catlas_map::{CircleMarker, LayerGroup, Point, Polyline};
use catlas_ui::{
    Theme, col, feature_icon, icon_badge, icons::IconName as I, kind_icon, kind_name, label, row,
};
use catlas_workspace::{Panel, WorkspaceHost};
use gpui::{
    Context, Div, FontWeight, InteractiveElement, MouseButton, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px, rgb, rgba,
};
use gpui_kit::component::{
    Disableable as _,
    button::{Button, ButtonVariants},
};
use std::collections::BTreeSet;

const ADDED: u32 = 0x31db85;
const DELETED: u32 = 0xff5264;
const MODIFIED: u32 = 0xff8b22;
const PREVIOUS: u32 = 0xffd6a1;

const MAX_INLINE_COORDS: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum HistoryFilter {
    #[default]
    All,
    Added,
    Modified,
    Deleted,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ChangeKind {
    Added,
    Modified,
    Reshaped,
    Deleted,
}

impl ChangeKind {
    fn of(change: &Change) -> Self {
        match change.action() {
            "+ Added" => Self::Added,
            "- Deleted" => Self::Deleted,
            "~ Reshaped" => Self::Reshaped,
            _ => Self::Modified,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Added => "Added",
            Self::Modified => "Modified",
            Self::Reshaped => "Reshaped",
            Self::Deleted => "Deleted",
        }
    }

    fn icon(self) -> I {
        match self {
            Self::Added => I::Plus,
            Self::Modified => I::Pencil,
            Self::Reshaped => I::Route,
            Self::Deleted => I::Minus,
        }
    }
}

impl HistoryFilter {
    fn matches(self, kind: ChangeKind) -> bool {
        match self {
            Self::All => true,
            Self::Added => kind == ChangeKind::Added,
            Self::Modified => matches!(kind, ChangeKind::Modified | ChangeKind::Reshaped),
            Self::Deleted => kind == ChangeKind::Deleted,
        }
    }
}

#[derive(Clone, Copy)]
struct Tone {
    text: u32,
    bg: u32,
    border: u32,
}

fn tone_added(light: bool) -> Tone {
    if light {
        Tone {
            text: 0x06604d,
            bg: 0x08776116,
            border: 0x08776140,
        }
    } else {
        Tone {
            text: 0x6ee5ba,
            bg: 0x31db851c,
            border: 0x31db8544,
        }
    }
}

fn tone_modified(light: bool) -> Tone {
    if light {
        Tone {
            text: 0x9c4800,
            bg: 0xff8b2218,
            border: 0xd96d0d44,
        }
    } else {
        Tone {
            text: 0xffb469,
            bg: 0xff8b221c,
            border: 0xff8b2244,
        }
    }
}

fn tone_deleted(light: bool) -> Tone {
    if light {
        Tone {
            text: 0xa61c2e,
            bg: 0xff526414,
            border: 0xd6364944,
        }
    } else {
        Tone {
            text: 0xff9aa5,
            bg: 0xff52641a,
            border: 0xff526444,
        }
    }
}

fn tone_warning(light: bool) -> Tone {
    if light {
        Tone {
            text: 0x8a4f06,
            bg: 0xd17b0f16,
            border: 0xd17b0f44,
        }
    } else {
        Tone {
            text: 0xffcc70,
            bg: 0xffbc531a,
            border: 0xffbc5344,
        }
    }
}

fn tone_for_kind(kind: ChangeKind, light: bool) -> Tone {
    match kind {
        ChangeKind::Added => tone_added(light),
        ChangeKind::Modified | ChangeKind::Reshaped => tone_modified(light),
        ChangeKind::Deleted => tone_deleted(light),
    }
}

fn format_coord(v: f64) -> String {
    if !v.is_finite() {
        return "invalid".into();
    }
    let formatted = format!("{v:.2}");
    let trimmed = formatted.trim_end_matches('0').trim_end_matches('.');
    if trimmed == "-0" || trimmed.is_empty() {
        "0".into()
    } else {
        trimmed.to_owned()
    }
}

fn entity_geometry_kind(e: &HistoryEntity) -> Option<Kind> {
    match (e.kind.as_str(), e.shape.as_deref()) {
        ("node", _) => Some(Kind::Node),
        ("way", Some("area")) => Some(Kind::Area),
        ("way", _) => Some(Kind::Line),
        _ => None,
    }
}

fn entity_shape_label(e: &HistoryEntity) -> String {
    if let Some(k) = entity_geometry_kind(e) {
        return kind_name(k).to_owned();
    }
    match e.shape.as_deref() {
        Some(s) if !s.is_empty() => {
            let mut chars = s.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => "Relation".into(),
            }
        }
        _ => "Relation".into(),
    }
}

fn entity_geometry_icon(e: &HistoryEntity) -> I {
    entity_geometry_kind(e).map_or(I::Layers, kind_icon)
}

fn change_title_and_meta(
    change: &Change,
    locale: &str,
    include_version: bool,
) -> (String, String, I) {
    let primary = change.entity();
    let fallback = if change.after.is_some() {
        change.before.as_ref().map(|s| &s.entity)
    } else {
        None
    };
    let primary_kind = entity_geometry_kind(primary);
    let fallback_kind = fallback.and_then(entity_geometry_kind);

    let matched_feature = primary_kind
        .and_then(|k| match_feature(k, &primary.tags))
        .or_else(|| {
            fallback
                .zip(fallback_kind)
                .and_then(|(e, k)| match_feature(k, &e.tags))
        });

    let type_name = matched_feature
        .map(|f| f.label(locale).to_owned())
        .unwrap_or_else(|| entity_shape_label(primary));

    let custom_name = primary
        .tags
        .get("name")
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            fallback
                .and_then(|e| e.tags.get("name"))
                .filter(|s| !s.trim().is_empty())
        })
        .cloned();

    let version_text = if !include_version {
        String::new()
    } else {
        match (&change.before, &change.after) {
            (Some(b), Some(a)) if b.entity.version != a.entity.version => {
                format!("v{} → v{}", b.entity.version, a.entity.version)
            }
            (_, Some(a)) => format!("v{}", a.entity.version),
            (Some(b), None) => format!("v{}", b.entity.version),
            (None, None) => String::new(),
        }
    };

    let id_part = format!("#{}", primary.id);
    let (title, meta) = if let Some(name) = custom_name {
        if version_text.is_empty() {
            (name, format!("{type_name} · {id_part}"))
        } else {
            (name, format!("{type_name} · {id_part} · {version_text}"))
        }
    } else if version_text.is_empty() {
        (type_name, id_part)
    } else {
        (type_name, format!("{id_part} · {version_text}"))
    };

    let icon = matched_feature.map_or_else(|| entity_geometry_icon(primary), feature_icon);
    (title, meta, icon)
}

fn change_summary_text(change: &Change) -> Option<String> {
    match (&change.before, &change.after) {
        (None, Some(after)) => {
            let mut parts = Vec::new();
            if after.entity.kind == "node"
                && let Some(p) = after.entity.geom
            {
                let mut coords = format!("X {} · Z {}", format_coord(p.x), format_coord(p.z));
                if p.y != 0.0 {
                    coords.push_str(&format!(" · Y {}", format_coord(p.y)));
                }
                parts.push(coords);
            } else if let Some(v) = path_vertex_count(after) {
                parts.push(if v == 1 {
                    "1 vertex".into()
                } else {
                    format!("{v} vertices")
                });
            }
            let tag_count = after.entity.tags.len();
            if tag_count > 0 {
                parts.push(if tag_count == 1 {
                    "1 tag".into()
                } else {
                    format!("{tag_count} tags")
                });
            }
            (!parts.is_empty()).then(|| parts.join(" · "))
        }
        (Some(before), None) => {
            let mut parts = Vec::new();
            if before.entity.kind == "node"
                && let Some(p) = before.entity.geom
            {
                parts.push(format!("X {} · Z {}", format_coord(p.x), format_coord(p.z)));
            } else if let Some(v) = path_vertex_count(before) {
                parts.push(if v == 1 {
                    "1 vertex".into()
                } else {
                    format!("{v} vertices")
                });
            }
            let tag_count = before.entity.tags.len();
            if tag_count > 0 {
                parts.push(if tag_count == 1 {
                    "1 tag".into()
                } else {
                    format!("{tag_count} tags")
                });
            }
            (!parts.is_empty()).then(|| parts.join(" · "))
        }
        (Some(before), Some(after)) => {
            let mut parts = Vec::new();
            let old_name = before.entity.tags.get("name").filter(|s| !s.is_empty());
            let new_name = after.entity.tags.get("name").filter(|s| !s.is_empty());
            let renamed = old_name != new_name && old_name.is_some() && new_name.is_some();

            if before.entity.shape != after.entity.shape {
                parts.push(format!(
                    "{} → {}",
                    entity_shape_label(&before.entity),
                    entity_shape_label(&after.entity)
                ));
            } else if before.paths != after.paths {
                if after.entity.kind == "node" {
                    parts.push("Moved".into());
                } else if !after.entity.direct {
                    parts.push("Reshaped via vertex".into());
                } else {
                    let prev_n = path_vertex_count(before);
                    let next_n = path_vertex_count(after);
                    if let (Some(p), Some(n)) = (prev_n, next_n)
                        && p != n
                    {
                        parts.push(format!("{p} → {n} vertices"));
                    } else {
                        parts.push("Geometry updated".into());
                    }
                }
            }

            let (added_t, mod_t, del_t) = count_tag_changes(&before.entity, &after.entity);
            let total_tag_changes = added_t + mod_t + del_t;
            if renamed && total_tag_changes == 1 {
                parts.push(format!("{} → {}", old_name.unwrap(), new_name.unwrap()));
            } else {
                if renamed {
                    parts.push("Renamed".into());
                }
                if total_tag_changes > 0 {
                    let other_tags = if renamed {
                        total_tag_changes.saturating_sub(1)
                    } else {
                        total_tag_changes
                    };
                    if other_tags > 0 {
                        parts.push(if other_tags == 1 {
                            "1 tag changed".into()
                        } else {
                            format!("{other_tags} tags changed")
                        });
                    }
                }
            }

            if before.entity.kind == "relation" && before.entity.members != after.entity.members {
                parts.push("Members updated".into());
            }

            (!parts.is_empty()).then(|| parts.join(" · "))
        }
        (None, None) => None,
    }
}

fn path_vertex_count(snapshot: &Snapshot) -> Option<usize> {
    if snapshot.paths.is_empty() {
        return None;
    }
    let is_area = snapshot.entity.shape.as_deref() == Some("area");
    let count: usize = snapshot
        .paths
        .iter()
        .map(|p| {
            if is_area && p.len() > 1 && p.first() == p.last() {
                p.len() - 1
            } else {
                p.len()
            }
        })
        .sum();
    Some(count)
}

fn count_tag_changes(before: &HistoryEntity, after: &HistoryEntity) -> (usize, usize, usize) {
    let keys: BTreeSet<&String> = before.tags.keys().chain(after.tags.keys()).collect();
    let (mut added, mut modified, mut deleted) = (0, 0, 0);
    for k in keys {
        match (before.tags.get(k), after.tags.get(k)) {
            (None, Some(_)) => added += 1,
            (Some(_), None) => deleted += 1,
            (Some(a), Some(b)) if a != b => modified += 1,
            _ => {}
        }
    }
    (added, modified, deleted)
}

fn diff_symbol(symbol: &'static str, tone: Tone) -> Div {
    div()
        .w(px(16.))
        .h(px(16.))
        .flex_none()
        .rounded_sm()
        .bg(rgba(tone.bg))
        .border_1()
        .border_color(rgba(tone.border))
        .flex()
        .items_center()
        .justify_center()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(tone.text))
        .child(symbol)
}

fn color_swatch(t: &'static Theme, value: &str) -> Option<Div> {
    let color = parse_hex_color(value)?;
    Some(
        div()
            .w(px(10.))
            .h(px(10.))
            .flex_none()
            .rounded_sm()
            .bg(rgb(color))
            .border_1()
            .border_color(rgb(t.line)),
    )
}

fn value_with_swatch(t: &'static Theme, key: &str, value: &str, text_color: u32) -> Div {
    let mut r = row().gap_1().min_w_0();
    if key == "colour"
        && let Some(swatch) = color_swatch(t, value)
    {
        r = r.child(swatch);
    }
    r.child(
        div()
            .text_xs()
            .text_color(rgb(text_color))
            .child(value.to_owned()),
    )
}

fn action_pill(kind: ChangeKind, light: bool) -> Div {
    let tone = tone_for_kind(kind, light);
    row()
        .gap_1()
        .flex_none()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(rgba(tone.bg))
        .border_1()
        .border_color(rgba(tone.border))
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(tone.text))
        .child(kind.icon())
        .child(kind.label())
}

fn stat_chip(text: String, tone: Tone) -> Div {
    div()
        .flex_none()
        .px_1p5()
        .py_0p5()
        .rounded_full()
        .bg(rgba(tone.bg))
        .border_1()
        .border_color(rgba(tone.border))
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(tone.text))
        .child(text)
}

fn section_heading(t: &'static Theme, title: &'static str, count: usize) -> Div {
    row()
        .justify_between()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(t.muted))
                .child(title),
        )
        .child(
            div()
                .text_xs()
                .px_1p5()
                .py_0p5()
                .rounded_sm()
                .bg(rgb(t.control))
                .text_color(rgb(t.muted))
                .child(count.to_string()),
        )
}

fn coord_cell(t: &'static Theme, axis: &'static str, value: f64) -> Div {
    col()
        .flex_1()
        .min_w_0()
        .gap_0p5()
        .px_2()
        .py_1p5()
        .rounded_md()
        .bg(rgb(t.control))
        .border_1()
        .border_color(rgb(t.line))
        .child(label(t, axis))
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(t.text))
                .truncate()
                .child(format_coord(value)),
        )
}

#[derive(Default)]
pub struct History {
    generation: u64,
    pub entries: Vec<HistoryEntry>,
    more: bool,
    loading: bool,
    error: Option<String>,
    pub detail: Option<i64>,
    items: Vec<Change>,
    selected: Option<usize>,
    side: Option<bool>,
    filter: HistoryFilter,
    coords_open: bool,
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

fn point(p: &ApiPoint) -> Point {
    Point::new(p.x, p.z)
}

pub trait HistoryHost: WorkspaceHost {
    fn history(&self) -> &History;
    fn history_mut(&mut self) -> &mut History;
    fn viewport(&mut self, cx: &mut Context<Self>);
    fn client() -> catlas_api_client::CatlasApiClient;
    fn changesets(&mut self, cx: &mut Context<Self>) {
        self.shared_mut().cursor = None;
        self.shared_mut().panel = Panel::History;
        self.history_mut().reset();
        self.layers(cx);
        self.more_history(cx);
    }

    fn select_history(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        self.history_mut().selected = index;
        self.history_mut().side = None;
        self.history_mut().coords_open = false;
        self.fit_history(cx);
        self.layers(cx);
        cx.notify();
    }

    fn history_back(&mut self, cx: &mut Context<Self>) {
        if self.history().selected.is_some() {
            self.select_history(None, cx);
        } else if self.history_mut().detail.take().is_some() {
            self.history_mut().generation += 1;
            self.history_mut().loading = false;
            self.history_mut().error = None;
            self.history_mut().items.clear();
            self.history_mut().side = None;
            self.history_mut().filter = HistoryFilter::All;
            self.history_mut().coords_open = false;
            self.layers(cx);
            self.viewport(cx);
        } else {
            self.leave_history(cx);
        }
        cx.notify();
    }

    fn leave_history(&mut self, cx: &mut Context<Self>) {
        self.shared_mut().panel = Panel::Inspect;
        self.history_mut().reset();
        self.layers(cx);
        self.viewport(cx);
        cx.notify();
    }

    fn history_layers(&self, cx: &mut Context<Self>) {
        let mut group = LayerGroup::default();
        for after in [false, true] {
            if self.history().side.is_some_and(|s| s != after) {
                continue;
            }
            for (i, c) in self.history().visible() {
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
        self.shared().map.update(cx, |m, cx| {
            m.cancel_press();
            m.overlay = LayerGroup::default();
            m.set_layers(group, cx)
        });
    }

    fn render_history_sidebar(&self, sidebar_w: f32, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let h = self.history();
        let locale = &self.shared().locale;

        let (title, subtitle, back_label, show_close) = if let Some(id) = h.detail {
            if let Some(change) = h.selected.and_then(|idx| h.items.get(idx)) {
                let (feat_title, _, _) = change_title_and_meta(change, locale, false);
                let e = change.entity();
                (
                    feat_title,
                    format!("Changeset #{id} · {} #{}", entity_shape_label(e), e.id),
                    format!("Back to changeset #{id}"),
                    true,
                )
            } else {
                let sub = if h.loading && h.items.is_empty() {
                    "Loading changes…".to_owned()
                } else if h.items.is_empty() {
                    "Published changeset".to_owned()
                } else {
                    let direct_n = h.items.iter().filter(|c| c.entity().direct).count();
                    let reshaped_n = h.items.len() - direct_n;
                    if reshaped_n > 0 && direct_n > 0 {
                        format!("{direct_n} direct · {reshaped_n} reshaped")
                    } else if h.items.len() == 1 {
                        "1 feature change".to_owned()
                    } else {
                        format!("{} feature changes", h.items.len())
                    }
                };
                (
                    format!("Changeset #{id}"),
                    sub,
                    "Back to history".to_owned(),
                    true,
                )
            }
        } else {
            let sub = if h.loading && h.entries.is_empty() {
                "Loading published changesets…".to_owned()
            } else if h.entries.is_empty() {
                "Published changesets".to_owned()
            } else if h.more {
                format!("{}+ published changesets", h.entries.len())
            } else if h.entries.len() == 1 {
                "1 published changeset".to_owned()
            } else {
                format!("{} published changesets", h.entries.len())
            };
            ("History".to_owned(), sub, "Close history".to_owned(), false)
        };

        let mut header = row()
            .flex_none()
            .gap_2p5()
            .px_4()
            .pt_4()
            .pb_3()
            .border_b_1()
            .border_color(rgb(t.line))
            .child(
                Button::new("history-back")
                    .icon(I::ArrowLeft)
                    .ghost()
                    .bg(rgb(t.control))
                    .border_1()
                    .border_color(rgb(t.line))
                    .w(px(30.))
                    .h(px(30.))
                    .tooltip(back_label.clone())
                    .accessibility_label(back_label)
                    .on_click(cx.listener(|s, _, w, cx| {
                        s.history_back(cx);
                        s.shared().focus.focus(w, cx);
                        cx.notify();
                    })),
            )
            .child(
                col()
                    .gap_0()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(title),
                    )
                    .child(label(t, subtitle).truncate()),
            );

        if show_close {
            header = header.child(
                Button::new("close-history")
                    .icon(I::X)
                    .ghost()
                    .w(px(30.))
                    .h(px(30.))
                    .tooltip("Close history")
                    .accessibility_label("Close history")
                    .on_click(cx.listener(|s, _, w, cx| {
                        s.leave_history(cx);
                        s.shared().focus.focus(w, cx);
                        cx.notify();
                    })),
            );
        } else {
            header = header.child(
                Button::new("refresh-history")
                    .icon(I::RefreshCw)
                    .ghost()
                    .w(px(30.))
                    .h(px(30.))
                    .disabled(self.shared().busy)
                    .tooltip("Refresh history")
                    .accessibility_label("Refresh history")
                    .on_click(cx.listener(|s, _, _, cx| {
                        if !s.shared().busy {
                            s.changesets(cx);
                        }
                    })),
            );
        }

        let body = self.render_history_body(cx).p_4();
        col()
            .gap_0()
            .w(px(sidebar_w))
            .flex_none()
            .bg(rgb(t.panel))
            .child(header)
            .child(
                div()
                    .id(h.scroll_id())
                    .overflow_y_scroll()
                    .flex_1()
                    .min_h_0()
                    .child(body),
            )
    }
}

impl<T: HistoryHost> PanelExt for T {}
trait PanelExt: HistoryHost {
    fn more_history(&mut self, cx: &mut Context<Self>) {
        let slug = self.shared().slug.clone();
        let before = self.history().entries.last().map(|h| h.id);
        let generation = self.history_mut().start();
        cx.spawn(async move |this, cx| {
            let data = Self::client().history(&slug, before).await;
            let _ = this.update(cx, |s, cx| {
                if s.history().generation != generation || s.shared().panel != Panel::History {
                    return;
                }
                let h = s.history_mut();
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
        let slug = self.shared().slug.clone();
        self.history_mut().detail = Some(id);
        self.history_mut().items.clear();
        self.history_mut().selected = None;
        self.history_mut().side = None;
        self.history_mut().filter = HistoryFilter::All;
        self.history_mut().coords_open = false;
        let generation = self.history_mut().start();
        self.layers(cx);
        cx.spawn(async move |this, cx| {
            let data = Self::client().changeset_diff(&slug, id).await;
            let _ = this.update(cx, |s, cx| {
                if s.history().generation != generation || s.shared().panel != Panel::History {
                    return;
                }
                s.history_mut().loading = false;
                match data {
                    Ok(rows) => {
                        s.history_mut().items = changes(&rows);
                        s.select_history(None, cx);
                    }
                    Err(e) => s.history_mut().error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach()
    }

    fn fit_history(&self, cx: &mut Context<Self>) {
        let mut points = self
            .history()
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
            // Fit explicit history selections in the visible area of the full-width map.
            let mut camera = self.shared().camera;
            let covered = self.desktop_sidebar_space(camera.size.x as f32) as f64;
            let scale = (((camera.size.x - covered) * 0.78) / (max.x - min.x).max(1.))
                .min((camera.size.y * 0.78) / (max.y - min.y).max(1.));
            camera.zoom = (camera.projection.reference_zoom + scale.log2()).clamp(0., 22.);
            camera.center = (min + max) * 0.5;
            camera.pan(Point::new(-covered * 0.5, 0.));
            self.shared()
                .map
                .update(cx, |m, cx| m.set_view(camera.center, camera.zoom, cx));
        }
    }

    fn render_history_body(&self, cx: &mut Context<Self>) -> Div {
        let h = self.history();
        if let Some(id) = h.detail {
            if let Some(idx) = h.selected
                && let Some(change) = h.items.get(idx)
            {
                self.render_feature_detail(change, cx)
            } else {
                self.render_changeset_detail(id, cx)
            }
        } else {
            self.render_history_list(cx)
        }
    }

    fn render_history_list(&self, cx: &mut Context<Self>) -> Div {
        let h = self.history();
        let t = self.theme();
        let light = self.shared().light;
        let mut body = col().gap_2p5();

        if let Some(error) = &h.error {
            body = body.child(self.render_history_error("Unable to load history", error, cx));
        }

        if h.entries.is_empty() {
            if h.loading {
                return body.child(self.render_loading_card("Loading history…"));
            }
            if h.error.is_none() {
                return body.child(self.render_empty_card(
                    I::Clock,
                    "No published changesets",
                    "Published edits to this world will appear here.",
                ));
            }
            return body;
        }

        for (idx, entry) in h.entries.iter().enumerate() {
            let id = entry.id;
            let comment = entry
                .comment
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let timestamp = entry.published_at.format("%Y-%m-%d %H:%M UTC").to_string();

            let mut stats = row().gap_1().flex_none();
            if entry.added > 0 {
                stats = stats.child(stat_chip(format!("+{}", entry.added), tone_added(light)));
            }
            if entry.modified > 0 {
                stats = stats.child(stat_chip(
                    format!("~{}", entry.modified),
                    tone_modified(light),
                ));
            }
            if entry.deleted > 0 {
                stats = stats.child(stat_chip(
                    format!("−{}", entry.deleted),
                    tone_deleted(light),
                ));
            }
            if entry.added == 0 && entry.modified == 0 && entry.deleted == 0 {
                stats = stats.child(label(t, "No changes"));
            }

            let card = div()
                .id(("history-entry", idx))
                .rounded_xl()
                .bg(rgb(t.panel))
                .border_1()
                .border_color(rgb(t.line))
                .p_3()
                .flex()
                .flex_col()
                .gap_2()
                .cursor_pointer()
                .hover(move |d| d.bg(rgb(t.hover)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _, _, cx| {
                        if !s.shared().busy {
                            s.open_history(id, cx);
                            cx.notify();
                        }
                    }),
                )
                .child(
                    row()
                        .justify_between()
                        .gap_2()
                        .child(
                            row()
                                .gap_1p5()
                                .min_w_0()
                                .child(
                                    div()
                                        .flex_none()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_md()
                                        .bg(rgb(t.control))
                                        .border_1()
                                        .border_color(rgb(t.line))
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(t.text))
                                        .child(format!("#{id}")),
                                )
                                .child(label(t, timestamp).truncate()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_xs()
                                .text_color(rgb(t.muted))
                                .child(I::ChevronRight),
                        ),
                )
                .child(if let Some(text) = comment {
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(t.text))
                        .child(text.to_owned())
                } else {
                    div().text_xs().text_color(rgb(t.muted)).child("No comment")
                })
                .child(
                    row()
                        .justify_between()
                        .gap_2()
                        .child(
                            row()
                                .gap_1()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .flex_none()
                                        .text_xs()
                                        .text_color(rgb(t.muted))
                                        .child(I::UserRound),
                                )
                                .child(label(t, entry.editor.clone()).truncate()),
                        )
                        .child(stats),
                );

            body = body.child(card);
        }

        if h.loading {
            body = body.child(
                row()
                    .justify_center()
                    .py_2()
                    .child(label(t, "Loading older changesets…")),
            );
        } else if h.error.is_none() && h.more {
            body = body.child(
                Button::new("history-load-older")
                    .label("Load older changesets")
                    .h(px(34.))
                    .w_full()
                    .ghost()
                    .bg(rgb(t.control))
                    .border_1()
                    .border_color(rgb(t.line))
                    .on_click(cx.listener(|s, _, _, cx| {
                        if !s.shared().busy {
                            s.more_history(cx);
                            cx.notify();
                        }
                    })),
            );
        }

        body
    }

    fn render_changeset_detail(&self, id: i64, cx: &mut Context<Self>) -> Div {
        let h = self.history();
        let t = self.theme();
        let light = self.shared().light;
        let locale = &self.shared().locale;
        let mut body = col().gap_3();

        if let Some(entry) = h.entries.iter().find(|e| e.id == id) {
            let comment = entry
                .comment
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let summary_card = col()
                .gap_2()
                .p_3()
                .rounded_xl()
                .bg(rgb(t.control))
                .border_1()
                .border_color(rgb(t.line))
                .child(if let Some(text) = comment {
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(t.text))
                        .child(text.to_owned())
                } else {
                    div().text_xs().text_color(rgb(t.muted)).child("No comment")
                })
                .child(
                    row()
                        .flex_wrap()
                        .gap_x_3()
                        .gap_y_1()
                        .child(
                            row()
                                .gap_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .flex_none()
                                        .text_xs()
                                        .text_color(rgb(t.muted))
                                        .child(I::UserRound),
                                )
                                .child(label(t, entry.editor.clone()).truncate()),
                        )
                        .child(
                            row()
                                .gap_1()
                                .flex_none()
                                .child(
                                    div()
                                        .flex_none()
                                        .text_xs()
                                        .text_color(rgb(t.muted))
                                        .child(I::Clock),
                                )
                                .child(label(
                                    t,
                                    entry.published_at.format("%Y-%m-%d %H:%M UTC").to_string(),
                                )),
                        ),
                );
            body = body.child(summary_card);

            if !entry.ordered {
                body = body.child(self.render_warning_card(
                    "Legacy history",
                    "Only direct edits are listed. Some historical coordinates may be unavailable.",
                ));
            }
        }

        if let Some(error) = &h.error {
            body = body.child(self.render_history_error("Unable to load changeset", error, cx));
        }

        if h.loading {
            return body.child(self.render_loading_card("Loading feature changes…"));
        }

        if h.items.is_empty() {
            if h.error.is_none() {
                body = body.child(self.render_empty_card(
                    I::Layers,
                    "No feature changes",
                    "This changeset did not record any geometry or tag diffs.",
                ));
            }
            return body;
        }

        body = body.child(self.render_map_compare_card(true, cx));

        // Counts and filter bar
        let mut added_count = 0usize;
        let mut modified_count = 0usize;
        let mut deleted_count = 0usize;
        for c in &h.items {
            match ChangeKind::of(c) {
                ChangeKind::Added => added_count += 1,
                ChangeKind::Modified | ChangeKind::Reshaped => modified_count += 1,
                ChangeKind::Deleted => deleted_count += 1,
            }
        }
        let distinct_kinds = usize::from(added_count > 0)
            + usize::from(modified_count > 0)
            + usize::from(deleted_count > 0);
        let active_filter = match h.filter {
            HistoryFilter::Added if added_count == 0 => HistoryFilter::All,
            HistoryFilter::Modified if modified_count == 0 => HistoryFilter::All,
            HistoryFilter::Deleted if deleted_count == 0 => HistoryFilter::All,
            other => other,
        };
        body = body.child(self.render_history_filter_bar(
            h.items.len(),
            added_count,
            modified_count,
            deleted_count,
            distinct_kinds > 1,
            active_filter,
            cx,
        ));

        let mut direct_items = Vec::new();
        let mut reshaped_items = Vec::new();
        for (i, c) in h.items.iter().enumerate() {
            let kind = ChangeKind::of(c);
            if !active_filter.matches(kind) {
                continue;
            }
            if c.entity().direct {
                direct_items.push((i, c, kind));
            } else {
                reshaped_items.push((i, c, kind));
            }
        }

        if !direct_items.is_empty() {
            let mut list = col().gap_2();
            if !reshaped_items.is_empty() {
                list = list.child(section_heading(t, "DIRECT EDITS", direct_items.len()));
            }
            for (idx, c, kind) in direct_items {
                list = list.child(self.render_change_list_card(idx, c, kind, locale, light, cx));
            }
            body = body.child(list);
        }

        if !reshaped_items.is_empty() {
            let mut list = col().gap_2();
            list = list.child(section_heading(
                t,
                "AFFECTED GEOMETRY",
                reshaped_items.len(),
            ));
            for (idx, c, kind) in reshaped_items {
                list = list.child(self.render_change_list_card(idx, c, kind, locale, light, cx));
            }
            body = body.child(list);
        }

        body
    }

    fn render_change_list_card(
        &self,
        idx: usize,
        change: &Change,
        kind: ChangeKind,
        locale: &str,
        light: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let (title, meta, icon) = change_title_and_meta(change, locale, false);
        let summary = change_summary_text(change);

        let top_row = row()
            .gap_2()
            .px_3()
            .py_2p5()
            .child(icon_badge(t, icon, 28.))
            .child(
                col()
                    .gap_0p5()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.text))
                            .truncate()
                            .child(title),
                    )
                    .child(label(t, meta).truncate()),
            )
            .child(action_pill(kind, light));

        let mut card = div()
            .id(("history-item", idx))
            .rounded_lg()
            .bg(rgb(t.panel))
            .border_1()
            .border_color(rgb(t.line))
            .overflow_hidden()
            .flex()
            .flex_col()
            .cursor_pointer()
            .hover(move |d| d.bg(rgb(t.hover)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, _, _, cx| {
                    if !s.shared().busy {
                        s.select_history(Some(idx), cx);
                    }
                }),
            )
            .child(top_row);

        if let Some(summary) = summary {
            card = card.child(
                div()
                    .px_3()
                    .py_1p5()
                    .border_t_1()
                    .border_color(rgb(t.line))
                    .bg(rgb(t.control))
                    .text_xs()
                    .text_color(rgb(t.muted))
                    .truncate()
                    .child(summary),
            );
        }

        div().child(card)
    }

    fn render_feature_detail(&self, change: &Change, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let light = self.shared().light;
        let locale = &self.shared().locale;
        let kind = ChangeKind::of(change);
        let (title, meta, icon) = change_title_and_meta(change, locale, true);
        let has_both = change.before.is_some() && change.after.is_some();

        let mut body = col().gap_3();

        // 1. Feature identity card
        let old_name = change
            .before
            .as_ref()
            .and_then(|s| s.entity.tags.get("name"))
            .filter(|s| !s.is_empty());
        let new_name = change
            .after
            .as_ref()
            .and_then(|s| s.entity.tags.get("name"))
            .filter(|s| !s.is_empty());

        let mut header_card = col()
            .gap_2p5()
            .p_3()
            .rounded_xl()
            .bg(rgb(t.control))
            .border_1()
            .border_color(rgb(t.line))
            .child(
                row()
                    .gap_2p5()
                    .child(icon_badge(t, icon, 32.))
                    .child(
                        col()
                            .gap_0p5()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.text))
                                    .truncate()
                                    .child(title),
                            )
                            .child(label(t, meta).truncate()),
                    )
                    .child(action_pill(kind, light)),
            );

        if let (Some(old), Some(new)) = (old_name, new_name)
            && old != new
        {
            header_card = header_card.child(
                row()
                    .gap_1p5()
                    .flex_wrap()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(rgb(t.panel))
                    .border_1()
                    .border_color(rgb(t.line))
                    .text_xs()
                    .child(div().text_color(rgb(t.muted)).child("Renamed:"))
                    .child(div().text_color(rgb(t.muted)).child(old.clone()))
                    .child(div().text_color(rgb(t.muted)).child("→"))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(t.text))
                            .child(new.clone()),
                    ),
            );
        }

        body = body.child(header_card);

        // 2. Map view switcher when both sides exist
        if has_both {
            body = body.child(self.render_map_compare_card(false, cx));
        }

        // 3. Incomplete geometry warning
        let incomplete = change.before.as_ref().is_some_and(|s| s.incomplete)
            || change.after.as_ref().is_some_and(|s| s.incomplete);
        if incomplete {
            body = body.child(self.render_warning_card(
                "Incomplete historical geometry",
                "Some referenced coordinates were not available for this snapshot.",
            ));
        }

        // 4. Unified Tags diff card
        body = body.child(self.render_tags_diff_card(change));

        // 5. Unified Geometry diff card
        body = body.child(self.render_geometry_diff_card(change, cx));

        // 6. Members card (for relations or entities with roles / non-node members)
        let show_members = change.entity().kind == "relation"
            || change
                .before
                .iter()
                .chain(change.after.iter())
                .flat_map(|s| &s.entity.members)
                .any(|m| {
                    m.member_type != "node" || m.role.as_deref().is_some_and(|r| !r.is_empty())
                });
        if show_members {
            body = body.child(self.render_members_diff_card(change));
        }

        body
    }

    fn render_map_compare_card(&self, full_legend: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let h = self.history();

        let mut track = row()
            .gap_1()
            .p_1()
            .rounded_lg()
            .bg(rgb(t.panel))
            .border_1()
            .border_color(rgb(t.line));

        for (id, title, side) in [
            ("history-side-both", "Both", None),
            ("history-side-before", "Before", Some(false)),
            ("history-side-after", "After", Some(true)),
        ] {
            let active = h.side == side;
            let btn = Button::new(id)
                .label(title)
                .flex_1()
                .h(px(26.))
                .rounded_md()
                .toggled(active)
                .on_click(cx.listener(move |s, _, _, cx| {
                    if !s.shared().busy {
                        s.history_mut().side = side;
                        s.layers(cx);
                        cx.notify();
                    }
                }));
            let btn = if active {
                btn.primary()
            } else {
                btn.ghost().text_color(rgb(t.muted))
            };
            track = track.child(btn);
        }

        let legend_items: &[(&str, u32)] = if full_legend {
            &[
                ("Added", ADDED),
                ("Modified", MODIFIED),
                ("Deleted", DELETED),
                ("Before", PREVIOUS),
            ]
        } else {
            &[("Before", PREVIOUS), ("After", MODIFIED)]
        };

        let dot_border = if self.shared().light {
            0x16293233
        } else {
            0x00000055
        };
        let mut legend = row().flex_wrap().gap_x_2().gap_y_1().px_0p5();
        for &(text, color) in legend_items {
            legend = legend.child(
                row()
                    .gap_1()
                    .child(
                        div()
                            .w(px(7.))
                            .h(px(7.))
                            .flex_none()
                            .rounded_full()
                            .bg(rgb(color))
                            .border_1()
                            .border_color(rgba(dot_border)),
                    )
                    .child(label(t, text)),
            );
        }

        col()
            .gap_2()
            .p_2p5()
            .rounded_xl()
            .bg(rgb(t.control))
            .border_1()
            .border_color(rgb(t.line))
            .child(track)
            .child(legend)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_history_filter_bar(
        &self,
        total: usize,
        added: usize,
        modified: usize,
        deleted: usize,
        interactive: bool,
        active: HistoryFilter,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let light = self.shared().light;
        let mut bar = div().flex().flex_wrap().items_center().gap_1p5();

        if interactive {
            let filter_btn =
                |id: &'static str, target: HistoryFilter, text: String, tone: Option<Tone>| {
                    let selected = active == target;
                    let mut btn = Button::new(id)
                        .h(px(26.))
                        .px_2()
                        .rounded_full()
                        .toggled(selected)
                        .ghost()
                        .text_xs()
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.history_mut().filter = target;
                            cx.notify();
                        }));
                    if selected {
                        if let Some(tone) = tone {
                            btn = btn
                                .bg(rgba(tone.bg))
                                .border_1()
                                .border_color(rgba(tone.border))
                                .text_color(rgb(tone.text));
                        } else {
                            btn = btn
                                .bg(rgb(t.control))
                                .border_1()
                                .border_color(rgb(t.accent))
                                .text_color(rgb(t.text));
                        }
                    } else {
                        btn = btn
                            .bg(rgb(t.control))
                            .border_1()
                            .border_color(rgb(t.line))
                            .text_color(rgb(t.muted));
                    }
                    btn.child(
                        div()
                            .font_weight(if selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .child(text),
                    )
                };

            bar = bar.child(filter_btn(
                "history-filter-all",
                HistoryFilter::All,
                format!("All {total}"),
                None,
            ));
            if added > 0 {
                bar = bar.child(filter_btn(
                    "history-filter-added",
                    HistoryFilter::Added,
                    format!("+{added} Added"),
                    Some(tone_added(light)),
                ));
            }
            if modified > 0 {
                bar = bar.child(filter_btn(
                    "history-filter-modified",
                    HistoryFilter::Modified,
                    format!("~{modified} Modified"),
                    Some(tone_modified(light)),
                ));
            }
            if deleted > 0 {
                bar = bar.child(filter_btn(
                    "history-filter-deleted",
                    HistoryFilter::Deleted,
                    format!("−{deleted} Deleted"),
                    Some(tone_deleted(light)),
                ));
            }
        } else {
            let static_pill = |icon: I, text: String, tone: Tone| {
                row()
                    .gap_1()
                    .px_2p5()
                    .py_1()
                    .rounded_full()
                    .bg(rgba(tone.bg))
                    .border_1()
                    .border_color(rgba(tone.border))
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(tone.text))
                    .child(icon)
                    .child(text)
            };
            if added > 0 {
                bar = bar.child(static_pill(
                    I::Plus,
                    format!("{added} Added"),
                    tone_added(light),
                ));
            }
            if modified > 0 {
                bar = bar.child(static_pill(
                    I::Pencil,
                    format!("{modified} Modified"),
                    tone_modified(light),
                ));
            }
            if deleted > 0 {
                bar = bar.child(static_pill(
                    I::Minus,
                    format!("{deleted} Deleted"),
                    tone_deleted(light),
                ));
            }
        }

        bar
    }

    fn render_tags_diff_card(&self, change: &Change) -> Div {
        let t = self.theme();
        let light = self.shared().light;
        let added_tone = tone_added(light);
        let modified_tone = tone_modified(light);
        let removed_tone = tone_deleted(light);

        let mut changed_rows = Vec::new();
        let mut unchanged_rows = Vec::new();

        match (&change.before, &change.after) {
            (None, Some(after)) => {
                for (k, v) in &after.entity.tags {
                    changed_rows.push(
                        row()
                            .gap_1p5()
                            .items_start()
                            .min_w_0()
                            .child(diff_symbol("+", added_tone))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_x_1p5()
                                    .gap_y_0p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(t.muted))
                                            .child(k.clone()),
                                    )
                                    .child(value_with_swatch(t, k, v, t.text)),
                            ),
                    );
                }
            }
            (Some(before), None) => {
                for (k, v) in &before.entity.tags {
                    changed_rows.push(
                        row()
                            .gap_1p5()
                            .items_start()
                            .min_w_0()
                            .child(diff_symbol("−", removed_tone))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_x_1p5()
                                    .gap_y_0p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(t.muted))
                                            .child(k.clone()),
                                    )
                                    .child(value_with_swatch(t, k, v, removed_tone.text)),
                            ),
                    );
                }
            }
            (Some(before), Some(after)) => {
                let keys: BTreeSet<&String> = before
                    .entity
                    .tags
                    .keys()
                    .chain(after.entity.tags.keys())
                    .collect();
                for k in keys {
                    match (before.entity.tags.get(k), after.entity.tags.get(k)) {
                        (None, Some(new_val)) => {
                            changed_rows.push(
                                row()
                                    .gap_1p5()
                                    .items_start()
                                    .min_w_0()
                                    .child(diff_symbol("+", added_tone))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_wrap()
                                            .items_center()
                                            .gap_x_1p5()
                                            .gap_y_0p5()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(t.muted))
                                                    .child(k.clone()),
                                            )
                                            .child(value_with_swatch(
                                                t,
                                                k,
                                                new_val,
                                                added_tone.text,
                                            )),
                                    ),
                            );
                        }
                        (Some(old_val), None) => {
                            changed_rows.push(
                                row()
                                    .gap_1p5()
                                    .items_start()
                                    .min_w_0()
                                    .child(diff_symbol("−", removed_tone))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_wrap()
                                            .items_center()
                                            .gap_x_1p5()
                                            .gap_y_0p5()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(t.muted))
                                                    .child(k.clone()),
                                            )
                                            .child(value_with_swatch(
                                                t,
                                                k,
                                                old_val,
                                                removed_tone.text,
                                            )),
                                    ),
                            );
                        }
                        (Some(old_val), Some(new_val)) if old_val != new_val => {
                            changed_rows.push(
                                row()
                                    .gap_1p5()
                                    .items_start()
                                    .min_w_0()
                                    .child(diff_symbol("~", modified_tone))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_wrap()
                                            .items_center()
                                            .gap_x_1p5()
                                            .gap_y_0p5()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(t.muted))
                                                    .child(k.clone()),
                                            )
                                            .child(value_with_swatch(t, k, old_val, t.muted))
                                            .child(
                                                div().text_xs().text_color(rgb(t.muted)).child("→"),
                                            )
                                            .child(value_with_swatch(t, k, new_val, t.text)),
                                    ),
                            );
                        }
                        (Some(val), Some(_)) => {
                            unchanged_rows.push(
                                row()
                                    .justify_between()
                                    .gap_2()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(t.muted))
                                            .child(k.clone()),
                                    )
                                    .child(value_with_swatch(t, k, val, t.text)),
                            );
                        }
                        (None, None) => {}
                    }
                }
            }
            (None, None) => {}
        }

        let badge_text = if !changed_rows.is_empty() {
            if change.before.is_some() && change.after.is_some() {
                format!("{} changed", changed_rows.len())
            } else if change.after.is_some() {
                format!("{} added", changed_rows.len())
            } else {
                format!("{} removed", changed_rows.len())
            }
        } else if !unchanged_rows.is_empty() {
            "Unchanged".to_owned()
        } else {
            "Empty".to_owned()
        };

        let mut content = col().gap_1p5().px_3().py_2p5();
        if changed_rows.is_empty() && unchanged_rows.is_empty() {
            content = content.child(label(t, "No tags"));
        } else {
            for r in &mut changed_rows.drain(..) {
                content = content.child(r);
            }
            if !unchanged_rows.is_empty() {
                let mut unchanged_box = col().gap_1();
                if change.before.is_some()
                    && change.after.is_some()
                    && count_tag_changes(
                        &change.before.as_ref().unwrap().entity,
                        &change.after.as_ref().unwrap().entity,
                    ) != (0, 0, 0)
                {
                    unchanged_box = unchanged_box
                        .pt_2()
                        .mt_1()
                        .border_t_1()
                        .border_color(rgb(t.line))
                        .child(label(t, "Unchanged tags"));
                }
                for r in unchanged_rows {
                    unchanged_box = unchanged_box.child(r);
                }
                content = content.child(unchanged_box);
            }
        }

        self.detail_section_card(I::Tags, "Tags", badge_text, content)
    }

    fn render_geometry_diff_card(&self, change: &Change, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let light = self.shared().light;
        let entity = change.entity();
        let geom_icon = entity_geometry_icon(entity);

        let shape_badge = match (&change.before, &change.after) {
            (Some(b), Some(a)) if b.entity.shape != a.entity.shape => format!(
                "{} → {}",
                entity_shape_label(&b.entity),
                entity_shape_label(&a.entity)
            ),
            _ => entity_shape_label(entity),
        };

        let mut content = col().gap_2().px_3().py_2p5();

        if entity.kind == "node" {
            let before_pt = change.before.as_ref().and_then(|s| {
                s.paths
                    .first()
                    .and_then(|p| p.first())
                    .copied()
                    .or(s.entity.geom)
            });
            let after_pt = change.after.as_ref().and_then(|s| {
                s.paths
                    .first()
                    .and_then(|p| p.first())
                    .copied()
                    .or(s.entity.geom)
            });

            match (before_pt, after_pt) {
                (Some(b), Some(a)) => {
                    let modified_tone = tone_modified(light);
                    let xz_changed = b.x != a.x || b.z != a.z;
                    let y_changed = b.y != a.y;
                    if xz_changed {
                        let from = format!("({}, {})", format_coord(b.x), format_coord(b.z));
                        let to = format!("({}, {})", format_coord(a.x), format_coord(a.z));
                        content = content.child(
                            row()
                                .gap_1p5()
                                .items_start()
                                .min_w_0()
                                .child(diff_symbol("~", modified_tone))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_x_1p5()
                                        .gap_y_0p5()
                                        .text_xs()
                                        .child(
                                            div()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(t.muted))
                                                .child("Position"),
                                        )
                                        .child(div().text_color(rgb(t.muted)).child(from))
                                        .child(div().text_color(rgb(t.muted)).child("→"))
                                        .child(div().text_color(rgb(t.text)).child(to)),
                                ),
                        );
                    }
                    if y_changed {
                        content = content.child(
                            row()
                                .gap_1p5()
                                .items_start()
                                .min_w_0()
                                .child(diff_symbol("~", modified_tone))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_x_1p5()
                                        .gap_y_0p5()
                                        .text_xs()
                                        .child(
                                            div()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(t.muted))
                                                .child("Height Y"),
                                        )
                                        .child(
                                            div().text_color(rgb(t.muted)).child(format_coord(b.y)),
                                        )
                                        .child(div().text_color(rgb(t.muted)).child("→"))
                                        .child(
                                            div().text_color(rgb(t.text)).child(format_coord(a.y)),
                                        ),
                                ),
                        );
                    }
                    if !xz_changed && !y_changed {
                        content = content.child(label(t, "Coordinates unchanged")).child(
                            row()
                                .gap_1p5()
                                .child(coord_cell(t, "X", a.x))
                                .child(coord_cell(t, "Y", a.y))
                                .child(coord_cell(t, "Z", a.z)),
                        );
                    }
                }
                (None, Some(p)) | (Some(p), None) => {
                    content = content.child(
                        row()
                            .gap_1p5()
                            .child(coord_cell(t, "X", p.x))
                            .child(coord_cell(t, "Y", p.y))
                            .child(coord_cell(t, "Z", p.z)),
                    );
                }
                (None, None) => {
                    content = content.child(label(t, "No coordinates available"));
                }
            }
        } else {
            let before_paths = change
                .before
                .as_ref()
                .map(|s| s.paths.as_slice())
                .unwrap_or(&[]);
            let after_paths = change
                .after
                .as_ref()
                .map(|s| s.paths.as_slice())
                .unwrap_or(&[]);
            let max_paths = before_paths.len().max(after_paths.len());

            if max_paths == 0 {
                content = content.child(label(t, "No coordinates available"));
            } else {
                let summary_line = match (&change.before, &change.after) {
                    (Some(b), Some(a)) => {
                        let prev_n = path_vertex_count(b).unwrap_or(0);
                        let next_n = path_vertex_count(a).unwrap_or(0);
                        if b.paths == a.paths {
                            format!("Coordinates unchanged ({next_n} vertices)")
                        } else if prev_n != next_n {
                            format!("{prev_n} → {next_n} vertices")
                        } else {
                            format!("Geometry updated ({next_n} vertices)")
                        }
                    }
                    (None, Some(a)) => {
                        let n = path_vertex_count(a).unwrap_or(0);
                        if n == 1 {
                            "1 vertex".to_owned()
                        } else {
                            format!("{n} vertices")
                        }
                    }
                    (Some(b), None) => {
                        let n = path_vertex_count(b).unwrap_or(0);
                        if n == 1 {
                            "1 vertex".to_owned()
                        } else {
                            format!("{n} vertices")
                        }
                    }
                    (None, None) => String::new(),
                };

                let total_points: usize = (0..max_paths)
                    .map(|i| {
                        let bl = before_paths.get(i).map_or(0, Vec::len);
                        let al = after_paths.get(i).map_or(0, Vec::len);
                        bl.max(al)
                    })
                    .sum();

                if !summary_line.is_empty() {
                    content = content.child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(t.text))
                            .child(summary_line),
                    );
                }

                let show_all = self.history().coords_open || total_points <= MAX_INLINE_COORDS;
                let mut rows_rendered = 0usize;
                let added_tone = tone_added(light);
                let modified_tone = tone_modified(light);
                let removed_tone = tone_deleted(light);

                for path_idx in 0..max_paths {
                    if !show_all && rows_rendered >= MAX_INLINE_COORDS {
                        break;
                    }
                    let bp = before_paths.get(path_idx).map(Vec::as_slice).unwrap_or(&[]);
                    let ap = after_paths.get(path_idx).map(Vec::as_slice).unwrap_or(&[]);
                    if max_paths > 1 {
                        content = content.child(label(t, format!("Path {}", path_idx + 1)));
                    }
                    let len = bp.len().max(ap.len());
                    for pt_idx in 0..len {
                        if !show_all && rows_rendered >= MAX_INLINE_COORDS {
                            break;
                        }
                        rows_rendered += 1;
                        let idx_label = div()
                            .w(px(22.))
                            .flex_none()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(format!("#{}", pt_idx + 1));

                        let pt_row = match (bp.get(pt_idx), ap.get(pt_idx)) {
                            (None, Some(a)) => row()
                                .gap_1p5()
                                .items_center()
                                .min_w_0()
                                .child(diff_symbol("+", added_tone))
                                .child(idx_label)
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_xs()
                                        .text_color(rgb(added_tone.text))
                                        .truncate()
                                        .child(format_point_xyz(*a)),
                                ),
                            (Some(b), None) => row()
                                .gap_1p5()
                                .items_center()
                                .min_w_0()
                                .child(diff_symbol("−", removed_tone))
                                .child(idx_label)
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_xs()
                                        .text_color(rgb(removed_tone.text))
                                        .truncate()
                                        .child(format_point_xyz(*b)),
                                ),
                            (Some(b), Some(a)) if b != a => row()
                                .gap_1p5()
                                .items_start()
                                .min_w_0()
                                .child(diff_symbol("~", modified_tone))
                                .child(idx_label)
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_x_1()
                                        .text_xs()
                                        .child(
                                            div()
                                                .text_color(rgb(t.muted))
                                                .child(format_point_xyz(*b)),
                                        )
                                        .child(div().text_color(rgb(t.muted)).child("→"))
                                        .child(
                                            div()
                                                .text_color(rgb(t.text))
                                                .child(format_point_xyz(*a)),
                                        ),
                                ),
                            (Some(p), Some(_)) => row()
                                .gap_1p5()
                                .items_center()
                                .min_w_0()
                                .child(
                                    div()
                                        .w(px(16.))
                                        .h(px(16.))
                                        .flex_none()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            div()
                                                .w(px(4.))
                                                .h(px(4.))
                                                .rounded_full()
                                                .bg(rgb(t.muted)),
                                        ),
                                )
                                .child(idx_label)
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_xs()
                                        .text_color(rgb(t.muted))
                                        .truncate()
                                        .child(format_point_xyz(*p)),
                                ),
                            (None, None) => continue,
                        };
                        content = content.child(pt_row);
                    }
                }

                if total_points > MAX_INLINE_COORDS {
                    let toggle_label = if self.history().coords_open {
                        "Show fewer coordinates".to_owned()
                    } else {
                        format!(
                            "Show all {total_points} coordinates (+{} more)",
                            total_points - MAX_INLINE_COORDS
                        )
                    };
                    content = content.child(
                        Button::new("toggle-history-coords")
                            .label(toggle_label)
                            .h(px(28.))
                            .w_full()
                            .ghost()
                            .bg(rgb(t.control))
                            .border_1()
                            .border_color(rgb(t.line))
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.history_mut().coords_open = !s.history().coords_open;
                                cx.notify();
                            })),
                    );
                }
            }
        }

        self.detail_section_card(geom_icon, "Geometry", shape_badge, content)
    }

    fn render_members_diff_card(&self, change: &Change) -> Div {
        let t = self.theme();
        let light = self.shared().light;
        let added_tone = tone_added(light);
        let removed_tone = tone_deleted(light);

        let before_members = change
            .before
            .as_ref()
            .map(|s| s.entity.members.as_slice())
            .unwrap_or(&[]);
        let after_members = change
            .after
            .as_ref()
            .map(|s| s.entity.members.as_slice())
            .unwrap_or(&[]);

        let render_member = |m: &RelationMember, text_color: u32| {
            let mut r = row().gap_1p5().flex_1().min_w_0();
            r = r.child(
                div()
                    .text_xs()
                    .text_color(rgb(text_color))
                    .truncate()
                    .child(format!("{} #{}", m.member_type, m.member_id)),
            );
            if let Some(role) = m.role.as_deref().filter(|r| !r.is_empty()) {
                r = r.child(
                    div()
                        .flex_none()
                        .px_1p5()
                        .py_0p5()
                        .rounded_sm()
                        .bg(rgb(t.control))
                        .border_1()
                        .border_color(rgb(t.line))
                        .text_xs()
                        .text_color(rgb(t.muted))
                        .child(role.to_owned()),
                );
            }
            r
        };

        let mut content = col().gap_1p5().px_3().py_2p5();
        if before_members.is_empty() && after_members.is_empty() {
            content = content.child(label(t, "No members"));
        } else {
            for m in before_members {
                if !after_members.contains(m) {
                    content = content.child(
                        row()
                            .gap_1p5()
                            .min_w_0()
                            .child(diff_symbol("−", removed_tone))
                            .child(render_member(m, removed_tone.text)),
                    );
                }
            }
            for m in after_members {
                if !before_members.contains(m) {
                    content = content.child(
                        row()
                            .gap_1p5()
                            .min_w_0()
                            .child(diff_symbol("+", added_tone))
                            .child(render_member(m, added_tone.text)),
                    );
                } else {
                    content = content.child(
                        row()
                            .gap_1p5()
                            .min_w_0()
                            .child(
                                div()
                                    .w(px(16.))
                                    .h(px(16.))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        div().w(px(4.)).h(px(4.)).rounded_full().bg(rgb(t.muted)),
                                    ),
                            )
                            .child(render_member(m, t.text)),
                    );
                }
            }
        }

        let count_label = if change.after.is_some() {
            format!("{}", after_members.len())
        } else {
            format!("{}", before_members.len())
        };
        self.detail_section_card(I::Layers, "Members", count_label, content)
    }

    fn detail_section_card(
        &self,
        icon: I,
        title: &'static str,
        badge: String,
        content: Div,
    ) -> Div {
        let t = self.theme();
        col()
            .gap_0()
            .rounded_xl()
            .bg(rgb(t.panel))
            .border_1()
            .border_color(rgb(t.line))
            .overflow_hidden()
            .child(
                row()
                    .justify_between()
                    .px_3()
                    .py_2()
                    .bg(rgb(t.control))
                    .border_b_1()
                    .border_color(rgb(t.line))
                    .child(
                        row()
                            .gap_1p5()
                            .child(div().text_xs().text_color(rgb(t.muted)).child(icon))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.text))
                                    .child(title),
                            ),
                    )
                    .child(label(t, badge)),
            )
            .child(content)
    }

    fn render_empty_card(&self, icon: I, title: &'static str, description: &'static str) -> Div {
        let t = self.theme();
        col()
            .items_center()
            .gap_3()
            .p_5()
            .rounded_xl()
            .bg(rgb(t.control))
            .border_1()
            .border_color(rgb(t.line))
            .child(icon_badge(t, icon, 36.))
            .child(
                col()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.text))
                            .child(title),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .text_center()
                            .child(description),
                    ),
            )
    }

    fn render_loading_card(&self, message: &'static str) -> Div {
        let t = self.theme();
        row()
            .justify_center()
            .gap_2()
            .p_4()
            .rounded_xl()
            .bg(rgb(t.control))
            .border_1()
            .border_color(rgb(t.line))
            .child(div().text_xs().text_color(rgb(t.muted)).child(I::Clock))
            .child(label(t, message))
    }

    fn render_warning_card(&self, title: &'static str, description: &'static str) -> Div {
        let t = self.theme();
        let tone = tone_warning(self.shared().light);
        row()
            .gap_2()
            .items_start()
            .p_3()
            .rounded_xl()
            .bg(rgba(tone.bg))
            .border_1()
            .border_color(rgba(tone.border))
            .child(
                div()
                    .pt_0p5()
                    .text_color(rgb(tone.text))
                    .child(I::TriangleAlert),
            )
            .child(
                col()
                    .gap_0p5()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(tone.text))
                            .child(title),
                    )
                    .child(label(t, description)),
            )
    }

    fn render_history_error(
        &self,
        title: &'static str,
        error: &str,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let tone = tone_deleted(self.shared().light);
        col()
            .gap_2p5()
            .p_3()
            .rounded_xl()
            .bg(rgba(tone.bg))
            .border_1()
            .border_color(rgba(tone.border))
            .child(
                row()
                    .gap_2()
                    .items_start()
                    .child(
                        div()
                            .pt_0p5()
                            .text_color(rgb(tone.text))
                            .child(I::TriangleAlert),
                    )
                    .child(
                        col()
                            .gap_0p5()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(tone.text))
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(t.muted))
                                    .child(SharedString::from(error.to_owned())),
                            ),
                    ),
            )
            .child(
                Button::new("history-retry")
                    .label("Try again")
                    .h(px(30.))
                    .px_3()
                    .ghost()
                    .bg(rgb(t.panel))
                    .border_1()
                    .border_color(rgb(t.line))
                    .on_click(cx.listener(|s, _, _, cx| {
                        if s.shared().busy {
                            return;
                        }
                        if let Some(id) = s.history().detail {
                            s.open_history(id, cx);
                        } else {
                            s.more_history(cx);
                        }
                        cx.notify();
                    })),
            )
    }
}

fn format_point_xyz(p: ApiPoint) -> String {
    format!(
        "{}, {}, {}",
        format_coord(p.x),
        format_coord(p.y),
        format_coord(p.z)
    )
}
