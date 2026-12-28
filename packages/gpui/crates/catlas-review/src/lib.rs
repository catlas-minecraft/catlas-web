#![cfg(target_arch = "wasm32")]
use catlas_core::{Change, Entity as FeatureEntity, Graph, Id, Kind, parse_hex_color};
use catlas_map::Point;
use catlas_ui::{
    Theme, col, feature_icon, icon_badge, icons::IconName as I, kind_icon, kind_name, label, row,
};
use catlas_workspace::{Panel, WorkspaceHost};
use gpui::{
    AppContext as _, Context, Div, Focusable as _, FontWeight, InteractiveElement, MouseButton,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder, px, rgb, rgba,
};
use gpui_kit::component::{
    Disableable as _, Sizable as _,
    button::{Button, ButtonVariants},
    input::{InputEvent, Textarea, TextareaState},
};
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum ReviewFilter {
    #[default]
    All,
    Create,
    Modify,
    Delete,
}

impl ReviewFilter {
    fn matches(self, action: &str) -> bool {
        match self {
            Self::All => true,
            Self::Create => action == "create",
            Self::Modify => action == "modify",
            Self::Delete => action == "delete",
        }
    }
}

pub struct ReviewState {
    pub filter: ReviewFilter,
    pub vertices_open: bool,
    pub comment: gpui::Entity<TextareaState>,
    pub clear_comment: bool,
    pub publish_error: Option<String>,
    _comment_sub: Subscription,
}

impl ReviewState {
    pub fn new<T: ReviewHost>(window: &mut Window, cx: &mut Context<T>) -> Self {
        let comment = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Describe your changes…")
                .soft_wrap(true)
                .auto_grow(2, 4)
        });
        let _comment_sub = cx.subscribe_in(&comment, window, |s, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                s.schedule_draft(cx);
            }
            if matches!(
                ev,
                InputEvent::PressEnter {
                    secondary: true,
                    ..
                }
            ) {
                s.publish_from_review(cx);
            }
        });
        Self {
            filter: ReviewFilter::All,
            vertices_open: false,
            comment,
            clear_comment: false,
            publish_error: None,
            _comment_sub,
        }
    }
}

#[derive(Clone, Copy)]
struct Tone {
    text: u32,
    bg: u32,
    border: u32,
}

fn tone_for_action(action: &str, light: bool) -> Tone {
    match action {
        "create" => {
            if light {
                Tone {
                    text: 0x06604d,
                    bg: 0x08776116,
                    border: 0x08776140,
                }
            } else {
                Tone {
                    text: 0x6ee5ba,
                    bg: 0x6ee5ba1a,
                    border: 0x6ee5ba44,
                }
            }
        }
        "delete" => tone_danger(light),
        _ => {
            if light {
                Tone {
                    text: 0x0f5c8f,
                    bg: 0x1f7ab816,
                    border: 0x1f7ab840,
                }
            } else {
                Tone {
                    text: 0x7ccbff,
                    bg: 0x67c4ff1a,
                    border: 0x67c4ff44,
                }
            }
        }
    }
}

fn tone_danger(light: bool) -> Tone {
    if light {
        Tone {
            text: 0x991b2c,
            bg: 0xad253714,
            border: 0xad253744,
        }
    } else {
        Tone {
            text: 0xffa69c,
            bg: 0xff968b18,
            border: 0xff968b44,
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

fn action_label(action: &str) -> &'static str {
    match action {
        "create" => "Added",
        "delete" => "Deleted",
        _ => "Modified",
    }
}

fn action_icon(action: &str) -> I {
    match action {
        "create" => I::Plus,
        "delete" => I::Minus,
        _ => I::Pencil,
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

fn vertex_count(e: &FeatureEntity) -> usize {
    if e.geometry_kind == Kind::Area {
        e.node_refs.len().saturating_sub(1)
    } else {
        e.node_refs.len()
    }
}

fn format_id(id: Id) -> String {
    let raw = id.raw();
    if raw < 0 {
        "New".into()
    } else {
        format!("#{raw}")
    }
}

fn entity_title_and_meta(
    id: Id,
    primary: &FeatureEntity,
    fallback: Option<&FeatureEntity>,
    locale: &str,
) -> (String, String, I) {
    let feature = primary
        .feature()
        .or_else(|| fallback.and_then(|e| e.feature()));
    let type_name = feature
        .map(|f| f.label(locale).to_owned())
        .unwrap_or_else(|| kind_name(primary.geometry_kind).to_owned());
    let custom_name = primary
        .tags
        .get("name")
        .or_else(|| fallback.and_then(|e| e.tags.get("name")))
        .filter(|s| !s.is_empty())
        .cloned();
    let id_text = format_id(id);
    let (title, meta) = if let Some(name) = custom_name {
        (name, format!("{type_name} · {id_text}"))
    } else {
        (type_name, id_text)
    };
    let icon = feature.map_or_else(|| kind_icon(primary.geometry_kind), feature_icon);
    (title, meta, icon)
}

fn format_validation_reason(entity: Option<&FeatureEntity>, reason: &str, locale: &str) -> String {
    if let Some(tag) = reason.strip_prefix("Missing ") {
        if let Some(field) = entity
            .and_then(|e| e.feature())
            .and_then(|f| f.editor.fields.iter().find(|field| field.tag == tag))
        {
            return format!("Missing required field: {}", field.label(locale));
        }
        return format!("Missing required tag: {tag}");
    }
    if let Some(tag) = reason.strip_prefix("Reserved tag: ") {
        return format!("Remove reserved tag \"{tag}\"");
    }
    match reason {
        "Invalid coordinates" => "Coordinates must be valid numbers".into(),
        "Missing node" => "References a missing vertex".into(),
        "Duplicate vertex" => "Contains duplicate consecutive vertices".into(),
        "Too few vertices" => "Add at least 2 vertices".into(),
        "Invalid ring" => "Close the area with at least 3 distinct vertices".into(),
        other => other.to_owned(),
    }
}

fn entity_center(graph: &Graph, entity: &FeatureEntity) -> Option<Point> {
    if entity.geometry_kind == Kind::Node {
        return (entity.geom.x.is_finite() && entity.geom.z.is_finite())
            .then_some(Point::new(entity.geom.x, entity.geom.z));
    }
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_z = f64::INFINITY;
    let mut max_z = f64::NEG_INFINITY;
    let mut found = false;
    for node_id in &entity.node_refs {
        if let Some(node) = graph.0.get(&Id::Node(*node_id))
            && node.geom.x.is_finite()
            && node.geom.z.is_finite()
        {
            min_x = min_x.min(node.geom.x);
            max_x = max_x.max(node.geom.x);
            min_z = min_z.min(node.geom.z);
            max_z = max_z.max(node.geom.z);
            found = true;
        }
    }
    found.then_some(Point::new((min_x + max_x) * 0.5, (min_z + max_z) * 0.5))
}

fn is_supporting_vertex(
    change: &Change<'_>,
    current: &Graph,
    base: &Graph,
    errored: &BTreeSet<Id>,
) -> bool {
    let Id::Node(node_id) = change.id else {
        return false;
    };
    if errored.contains(&change.id) {
        return false;
    }
    let untagged_before = change.before.is_none_or(|e| e.tags.is_empty());
    let untagged_after = change.after.is_none_or(|e| e.tags.is_empty());
    if !untagged_before || !untagged_after {
        return false;
    }
    current.parents(node_id).next().is_some() || base.parents(node_id).next().is_some()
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

fn geometry_summary_text(e: &FeatureEntity) -> String {
    match e.geometry_kind {
        Kind::Node => {
            let base = format!(
                "X {} · Z {}",
                format_coord(e.geom.x),
                format_coord(e.geom.z)
            );
            if e.geom.y != 0.0 {
                format!("{base} · Y {}", format_coord(e.geom.y))
            } else {
                base
            }
        }
        Kind::Line | Kind::Area => {
            let n = vertex_count(e);
            if n == 1 {
                "1 vertex".into()
            } else {
                format!("{n} vertices")
            }
        }
    }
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

fn render_tag_diff_rows(t: &'static Theme, light: bool, change: &Change<'_>) -> Vec<Div> {
    let added_tone = tone_for_action("create", light);
    let modified_tone = tone_for_action("modify", light);
    let removed_tone = tone_danger(light);
    let mut rows = Vec::new();

    match (change.before, change.after) {
        (None, Some(after)) => {
            for (k, v) in &after.tags {
                rows.push(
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
            for (k, v) in &before.tags {
                rows.push(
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
            let keys: BTreeSet<&String> = before.tags.keys().chain(after.tags.keys()).collect();
            for k in keys {
                match (before.tags.get(k), after.tags.get(k)) {
                    (None, Some(new_val)) => {
                        rows.push(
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
                                        .child(value_with_swatch(t, k, new_val, added_tone.text)),
                                ),
                        );
                    }
                    (Some(old_val), None) => {
                        rows.push(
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
                                        .child(value_with_swatch(t, k, old_val, removed_tone.text)),
                                ),
                        );
                    }
                    (Some(old_val), Some(new_val)) if old_val != new_val => {
                        rows.push(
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
                                        .child(div().text_xs().text_color(rgb(t.muted)).child("→"))
                                        .child(value_with_swatch(t, k, new_val, t.text)),
                                ),
                        );
                    }
                    _ => {}
                }
            }
        }
        (None, None) => {}
    }

    rows
}

fn render_geometry_diff_rows(t: &'static Theme, light: bool, change: &Change<'_>) -> Vec<Div> {
    let modified_tone = tone_for_action("modify", light);
    let mut rows = Vec::new();

    match (change.before, change.after) {
        (None, Some(after)) => {
            rows.push(
                row()
                    .gap_1p5()
                    .min_w_0()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(kind_icon(after.geometry_kind)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(geometry_summary_text(after)),
                    ),
            );
        }
        (Some(before), None) => {
            rows.push(
                row()
                    .gap_1p5()
                    .min_w_0()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(kind_icon(before.geometry_kind)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(geometry_summary_text(before)),
                    ),
            );
        }
        (Some(before), Some(after)) => {
            if before.geometry_kind != after.geometry_kind {
                rows.push(
                    row()
                        .gap_1p5()
                        .items_center()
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
                                .text_xs()
                                .child(div().text_color(rgb(t.muted)).child("Shape"))
                                .child(
                                    div()
                                        .text_color(rgb(t.muted))
                                        .child(kind_name(before.geometry_kind)),
                                )
                                .child(div().text_color(rgb(t.muted)).child("→"))
                                .child(
                                    div()
                                        .text_color(rgb(t.text))
                                        .child(kind_name(after.geometry_kind)),
                                ),
                        ),
                );
            }
            if after.geometry_kind == Kind::Node {
                let xz_changed = before.geom.x != after.geom.x || before.geom.z != after.geom.z;
                let y_changed = before.geom.y != after.geom.y;
                if xz_changed {
                    let from = format!(
                        "({}, {})",
                        format_coord(before.geom.x),
                        format_coord(before.geom.z)
                    );
                    let to = format!(
                        "({}, {})",
                        format_coord(after.geom.x),
                        format_coord(after.geom.z)
                    );
                    rows.push(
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
                    rows.push(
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
                                        div()
                                            .text_color(rgb(t.muted))
                                            .child(format_coord(before.geom.y)),
                                    )
                                    .child(div().text_color(rgb(t.muted)).child("→"))
                                    .child(
                                        div()
                                            .text_color(rgb(t.text))
                                            .child(format_coord(after.geom.y)),
                                    ),
                            ),
                    );
                }
            } else if before.node_refs != after.node_refs {
                let prev_n = vertex_count(before);
                let next_n = vertex_count(after);
                let summary = if prev_n != next_n {
                    format!("{prev_n} → {next_n} vertices")
                } else {
                    format!("Geometry updated ({next_n} vertices)")
                };
                rows.push(
                    row()
                        .gap_1p5()
                        .items_center()
                        .min_w_0()
                        .child(diff_symbol("~", modified_tone))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .text_color(rgb(t.text))
                                .child(summary),
                        ),
                );
            }
        }
        (None, None) => {}
    }

    rows
}

pub trait ReviewHost: WorkspaceHost {
    fn review(&self) -> &ReviewState;
    fn review_mut(&mut self) -> &mut ReviewState;
    fn save(&mut self, comment: String, cx: &mut Context<Self>);

    fn sync_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.review().clear_comment {
            self.review_mut().clear_comment = false;
            if self
                .review()
                .comment
                .read(cx)
                .focus_handle(cx)
                .is_focused(window)
            {
                self.shared().focus.focus(window, cx);
            }
            self.review()
                .comment
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
    }

    fn publish_from_review(&mut self, cx: &mut Context<Self>) {
        if self.shared().busy {
            return;
        }
        let comment = self.review().comment.read(cx).value().trim().to_owned();
        self.save(comment, cx);
        cx.notify();
    }

    fn inspect_from_review(&mut self, id: Id, cx: &mut Context<Self>) {
        if self.shared().busy {
            return;
        }
        let target_center = self
            .shared()
            .editor
            .graph()
            .0
            .get(&id)
            .and_then(|e| entity_center(self.shared().editor.graph(), e))
            .or_else(|| {
                self.shared()
                    .editor
                    .base
                    .0
                    .get(&id)
                    .and_then(|e| entity_center(&self.shared().editor.base, e))
            });
        if let Some(center) = target_center {
            let zoom = self.shared().camera.zoom;
            self.shared()
                .map
                .update(cx, |map, cx| map.set_view(center, zoom, cx));
        }
        if self.shared().editor.graph().0.contains_key(&id) {
            self.shared_mut().editor.mode = None;
            self.shared_mut().editor.draft.clear();
            self.shared_mut().editor.selected = Some(id);
            self.shared_mut().panel = Panel::Inspect;
            self.layers(cx);
            self.schedule_draft(cx);
        }
        cx.notify();
    }

    fn render_review_sidebar(&self, width: f32, compact: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let light = self.shared().light;
        let locale = &self.shared().locale;
        let current_graph = self.shared().editor.graph();
        let errors = current_graph.validate();
        let changes = self.shared().editor.changes();
        let has_draft = !self.shared().editor.draft.is_empty();
        let dirty = self.shared().editor.dirty();

        let errored_ids: BTreeSet<Id> = errors.iter().map(|(id, _)| *id).collect();
        let mut feature_changes = Vec::new();
        let mut vertex_changes = Vec::new();
        for c in changes {
            if is_supporting_vertex(&c, current_graph, &self.shared().editor.base, &errored_ids) {
                vertex_changes.push(c);
            } else {
                feature_changes.push(c);
            }
        }

        let total_changes = feature_changes.len() + vertex_changes.len();
        let mut added_count = 0usize;
        let mut modified_count = 0usize;
        let mut deleted_count = 0usize;
        for c in feature_changes.iter().chain(vertex_changes.iter()) {
            match c.action {
                "create" => added_count += 1,
                "delete" => deleted_count += 1,
                _ => modified_count += 1,
            }
        }

        let subtitle = if total_changes == 0 {
            "No pending changes".to_owned()
        } else if vertex_changes.is_empty() {
            if total_changes == 1 {
                "1 pending change".to_owned()
            } else {
                format!("{total_changes} pending changes")
            }
        } else {
            let f_n = feature_changes.len();
            let v_n = vertex_changes.len();
            let f_unit = if f_n == 1 { "feature" } else { "features" };
            let v_unit = if v_n == 1 { "vertex" } else { "vertices" };
            format!("{f_n} {f_unit} · {v_n} {v_unit}")
        };

        // 1. Fixed panel header
        let header = row()
            .flex_none()
            .gap_2p5()
            .px_4()
            .pt_4()
            .pb_3()
            .border_b_1()
            .border_color(rgb(t.line))
            .child(
                Button::new("review-back")
                    .icon(I::ArrowLeft)
                    .ghost()
                    .bg(rgb(t.control))
                    .border_1()
                    .border_color(rgb(t.line))
                    .w(px(30.))
                    .h(px(30.))
                    .tooltip("Back to inspector")
                    .accessibility_label("Back to inspector")
                    .on_click(cx.listener(|s, _, w, cx| {
                        s.shared_mut().panel = Panel::Inspect;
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
                            .child("Review changes"),
                    )
                    .child(label(t, subtitle).truncate()),
            );

        // 2. Scrollable content body
        let mut body = col().gap_3().p_4();

        if total_changes == 0 && errors.is_empty() && !has_draft {
            body = body.child(self.render_review_empty(cx));
        } else {
            if has_draft {
                body = body.child(self.render_draft_notice(cx));
            }
            if !errors.is_empty() {
                body = body.child(self.render_validation_section(&errors, cx));
            }
            if total_changes > 0 {
                // Summary / filter bar
                let distinct_kinds = usize::from(added_count > 0)
                    + usize::from(modified_count > 0)
                    + usize::from(deleted_count > 0);
                let active_filter = match self.review().filter {
                    ReviewFilter::Create if added_count == 0 => ReviewFilter::All,
                    ReviewFilter::Modify if modified_count == 0 => ReviewFilter::All,
                    ReviewFilter::Delete if deleted_count == 0 => ReviewFilter::All,
                    other => other,
                };
                body = body.child(self.render_summary_bar(
                    total_changes,
                    added_count,
                    modified_count,
                    deleted_count,
                    distinct_kinds > 1,
                    active_filter,
                    cx,
                ));

                let filtered_features: Vec<&Change<'_>> = feature_changes
                    .iter()
                    .filter(|c| active_filter.matches(c.action))
                    .collect();
                let filtered_vertices: Vec<&Change<'_>> = vertex_changes
                    .iter()
                    .filter(|c| active_filter.matches(c.action))
                    .collect();

                if !filtered_features.is_empty() {
                    let mut list = col().gap_2();
                    if !errors.is_empty() || !filtered_vertices.is_empty() {
                        list = list.child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(t.muted))
                                .child("FEATURES"),
                        );
                    }
                    for (idx, c) in filtered_features.iter().enumerate() {
                        list = list.child(self.render_change_card(idx, c, false, locale, cx));
                    }
                    body = body.child(list);
                }

                if !filtered_vertices.is_empty() {
                    body = body.child(self.render_supporting_vertices(
                        &filtered_vertices,
                        filtered_features.is_empty(),
                        locale,
                        cx,
                    ));
                }
            }
        }

        // 3. Fixed bottom publish footer (shown whenever there are changes to publish or resolve)
        let show_footer = dirty
            || total_changes > 0
            || !errors.is_empty()
            || has_draft
            || !self.review().comment.read(cx).value().is_empty();
        let can_publish = !self.shared().busy && dirty && errors.is_empty() && !has_draft;
        let is_mac = cx.platform_info().is_mac();
        let footer = show_footer.then(|| {
            let status_hint = if !errors.is_empty() {
                let n = errors.len();
                let unit = if n == 1 { "issue" } else { "issues" };
                Some((
                    tone_danger(light).text,
                    format!("Fix {n} validation {unit} before publishing."),
                ))
            } else if has_draft {
                Some((
                    tone_warning(light).text,
                    "Finish or cancel your drawing before publishing.".to_owned(),
                ))
            } else {
                self.review()
                    .publish_error
                    .as_ref()
                    .map(|err| (tone_danger(light).text, err.clone()))
            };

            let mut f = col()
                .flex_none()
                .gap_2p5()
                .px_4()
                .py_3()
                .border_t_1()
                .border_color(rgb(t.line))
                .bg(rgb(t.panel));

            f = f.child(
                col()
                    .gap_1p5()
                    .child(
                        row()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(t.text))
                                    .child("Changeset comment"),
                            )
                            .child(label(t, "Optional")),
                    )
                    .child(
                        Textarea::new(&self.review().comment)
                            .small()
                            .w_full()
                            .disabled(self.shared().busy)
                            .aria_label("Changeset comment"),
                    ),
            );

            if let Some((color, text)) = status_hint {
                f = f.child(
                    row()
                        .gap_1p5()
                        .items_start()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(color))
                                .pt_0p5()
                                .child(I::TriangleAlert),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .text_color(rgb(color))
                                .child(text),
                        ),
                );
            }

            f.child(
                Button::new("publish-changes")
                    .primary()
                    .icon(I::Upload)
                    .label(if self.shared().busy {
                        "Publishing…"
                    } else {
                        "Publish changes"
                    })
                    .tooltip(if is_mac {
                        "Publish changes (⌘Enter)"
                    } else {
                        "Publish changes (Ctrl+Enter)"
                    })
                    .w_full()
                    .h(px(36.))
                    .disabled(!can_publish)
                    .on_click(cx.listener(|s, _, _, cx| s.publish_from_review(cx))),
            )
        });

        let mut sidebar = col()
            .gap_0()
            .w(px(self.sidebar_width(width, compact)))
            .flex_none()
            .bg(rgb(t.panel))
            .child(header)
            .child(
                div()
                    .id("panel")
                    .overflow_y_scroll()
                    .flex_1()
                    .min_h_0()
                    .child(body),
            );
        if let Some(footer) = footer {
            sidebar = sidebar.child(footer);
        }
        sidebar
    }
}

impl<T: ReviewHost> PanelExt for T {}
trait PanelExt: ReviewHost {
    fn render_review_empty(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        col()
            .items_center()
            .gap_3()
            .p_5()
            .rounded_xl()
            .bg(rgb(t.control))
            .border_1()
            .border_color(rgb(t.line))
            .child(icon_badge(t, I::Check, 36.))
            .child(
                col()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.text))
                            .child("No unpublished changes"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .text_center()
                            .child(
                                "Edit points, lines, or areas on the map. Your changes will appear here before publishing.",
                            ),
                    ),
            )
            .child(
                Button::new("empty-back-inspector")
                    .label("Back to inspector")
                    .h(px(32.))
                    .px_3()
                    .ghost()
                    .bg(rgb(t.panel))
                    .border_1()
                    .border_color(rgb(t.line))
                    .on_click(cx.listener(|s, _, w, cx| {
                        s.shared_mut().panel = Panel::Inspect;
                        s.shared().focus.focus(w, cx);
                        cx.notify();
                    })),
            )
    }

    fn render_draft_notice(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let tone = tone_warning(self.shared().light);
        col()
            .gap_2()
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
                                    .child("Drawing in progress"),
                            )
                            .child(label(
                                t,
                                "Finish or cancel your current shape before publishing.",
                            )),
                    ),
            )
            .child(
                row()
                    .gap_2()
                    .child(
                        Button::new("review-finish-draft")
                            .label("Back to drawing")
                            .h(px(28.))
                            .px_2p5()
                            .ghost()
                            .bg(rgb(t.panel))
                            .border_1()
                            .border_color(rgb(t.line))
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.shared_mut().panel = Panel::Inspect;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("review-cancel-draft")
                            .label("Cancel drawing")
                            .h(px(28.))
                            .px_2p5()
                            .ghost()
                            .on_click(cx.listener(|s, _, _, cx| {
                                if !s.shared().busy {
                                    s.shared_mut().editor.set_mode(None);
                                    s.layers(cx);
                                    s.schedule_draft(cx);
                                    cx.notify();
                                }
                            })),
                    ),
            )
    }

    fn render_validation_section(&self, errors: &[(Id, String)], cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let tone = tone_danger(self.shared().light);
        let locale = &self.shared().locale;
        let graph = self.shared().editor.graph();
        let count = errors.len();
        let heading = if count == 1 {
            "1 issue to fix".to_owned()
        } else {
            format!("{count} issues to fix")
        };

        let mut list = col()
            .gap_0()
            .rounded_lg()
            .bg(rgb(t.panel))
            .border_1()
            .border_color(rgba(tone.border))
            .overflow_hidden();

        for (idx, (id, reason)) in errors.iter().enumerate() {
            let entity = graph.0.get(id);
            let (title, meta, icon) = if let Some(e) = entity {
                entity_title_and_meta(*id, e, None, locale)
            } else {
                (format_id(*id), String::new(), I::TriangleAlert)
            };
            let message = format_validation_reason(entity, reason, locale);
            let target_id = *id;

            list = list.child(
                div()
                    .id(("review-error", idx))
                    .when(idx > 0, |d| d.border_t_1().border_color(rgb(t.line)))
                    .px_2p5()
                    .py_2()
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .hover(move |d| d.bg(rgb(t.hover)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, _, cx| s.inspect_from_review(target_id, cx)),
                    )
                    .child(
                        div()
                            .w(px(24.))
                            .h(px(24.))
                            .flex_none()
                            .rounded_md()
                            .bg(rgba(tone.bg))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .text_color(rgb(tone.text))
                            .child(icon),
                    )
                    .child(
                        col()
                            .gap_0p5()
                            .flex_1()
                            .min_w_0()
                            .child(
                                row()
                                    .gap_1p5()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(t.text))
                                            .truncate()
                                            .child(title),
                                    )
                                    .when(!meta.is_empty(), |r| {
                                        r.child(label(t, meta).flex_none())
                                    }),
                            )
                            .child(div().text_xs().text_color(rgb(tone.text)).child(message)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(I::ChevronRight),
                    ),
            );
        }

        col()
            .gap_2()
            .p_3()
            .rounded_xl()
            .bg(rgba(tone.bg))
            .border_1()
            .border_color(rgba(tone.border))
            .child(
                row()
                    .gap_2()
                    .child(div().text_color(rgb(tone.text)).child(I::TriangleAlert))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(tone.text))
                            .child(heading),
                    ),
            )
            .child(list)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_summary_bar(
        &self,
        total: usize,
        added: usize,
        modified: usize,
        deleted: usize,
        interactive: bool,
        active: ReviewFilter,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let light = self.shared().light;
        let mut bar = div().flex().flex_wrap().items_center().gap_1p5();

        if interactive {
            let filter_btn =
                |id: &'static str, target: ReviewFilter, text: String, tone: Option<Tone>| {
                    let selected = active == target;
                    let mut btn = Button::new(id)
                        .h(px(26.))
                        .px_2()
                        .rounded_full()
                        .toggled(selected)
                        .ghost()
                        .text_xs()
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.review_mut().filter = target;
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
                "review-filter-all",
                ReviewFilter::All,
                format!("All {total}"),
                None,
            ));
            if added > 0 {
                bar = bar.child(filter_btn(
                    "review-filter-create",
                    ReviewFilter::Create,
                    format!("+{added} Added"),
                    Some(tone_for_action("create", light)),
                ));
            }
            if modified > 0 {
                bar = bar.child(filter_btn(
                    "review-filter-modify",
                    ReviewFilter::Modify,
                    format!("~{modified} Modified"),
                    Some(tone_for_action("modify", light)),
                ));
            }
            if deleted > 0 {
                bar = bar.child(filter_btn(
                    "review-filter-delete",
                    ReviewFilter::Delete,
                    format!("−{deleted} Deleted"),
                    Some(tone_danger(light)),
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
                    tone_for_action("create", light),
                ));
            }
            if modified > 0 {
                bar = bar.child(static_pill(
                    I::Pencil,
                    format!("{modified} Modified"),
                    tone_for_action("modify", light),
                ));
            }
            if deleted > 0 {
                bar = bar.child(static_pill(
                    I::Minus,
                    format!("{deleted} Deleted"),
                    tone_danger(light),
                ));
            }
        }

        bar
    }

    fn render_change_card(
        &self,
        idx: usize,
        change: &Change<'_>,
        compact_vertex: bool,
        locale: &str,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let tone = tone_for_action(change.action, self.shared().light);
        let primary = change.after.or(change.before).unwrap();
        let fallback = if change.after.is_some() {
            change.before
        } else {
            None
        };
        let (title, meta, icon) = if compact_vertex {
            (
                format!("Vertex · {}", format_id(change.id)),
                String::new(),
                I::MapPin,
            )
        } else {
            entity_title_and_meta(change.id, primary, fallback, locale)
        };
        let target_id = change.id;
        let can_inspect = change.after.is_some();

        let badge = row()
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
            .child(action_icon(change.action))
            .child(action_label(change.action));

        let mut header_row = row()
            .gap_2()
            .px_3()
            .py_2p5()
            .bg(rgb(t.control))
            .child(icon_badge(t, icon, if compact_vertex { 24. } else { 28. }))
            .child(
                col()
                    .gap_0()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.text))
                            .truncate()
                            .child(title),
                    )
                    .when(!meta.is_empty(), |c| c.child(label(t, meta).truncate())),
            )
            .child(badge);

        if can_inspect {
            let btn_id = SharedString::from(format!(
                "review-inspect-{}-{idx}",
                if compact_vertex { "v" } else { "f" }
            ));
            header_row = header_row.child(
                Button::new(btn_id)
                    .icon(I::ArrowRight)
                    .ghost()
                    .w(px(26.))
                    .h(px(26.))
                    .tooltip("Inspect on map")
                    .accessibility_label("Inspect on map")
                    .on_click(cx.listener(move |s, _, _, cx| s.inspect_from_review(target_id, cx))),
            );
        }

        let geom_rows = render_geometry_diff_rows(t, self.shared().light, change);
        let tag_rows = render_tag_diff_rows(t, self.shared().light, change);

        let mut card = col()
            .gap_0()
            .rounded_lg()
            .bg(rgb(t.panel))
            .border_1()
            .border_color(rgb(t.line))
            .overflow_hidden()
            .child(header_row);

        if !geom_rows.is_empty() || !tag_rows.is_empty() {
            let mut details = col()
                .gap_1p5()
                .px_3()
                .py_2()
                .border_t_1()
                .border_color(rgb(t.line))
                .bg(rgb(t.panel));
            for r in geom_rows {
                details = details.child(r);
            }
            for r in tag_rows {
                details = details.child(r);
            }
            card = card.child(details);
        }

        card
    }

    fn render_supporting_vertices(
        &self,
        vertices: &[&Change<'_>],
        expanded_by_default: bool,
        locale: &str,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let open = self.review().vertices_open || expanded_by_default;
        let count = vertices.len();

        let toggle = div()
            .id("toggle-review-vertices")
            .py_1()
            .flex()
            .items_center()
            .justify_between()
            .cursor_pointer()
            .hover(move |d| d.text_color(rgb(t.text)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    s.review_mut().vertices_open = !s.review().vertices_open;
                    cx.notify();
                }),
            )
            .child(
                row()
                    .gap_1p5()
                    .child(div().text_color(rgb(t.muted)).child(if open {
                        I::ChevronDown
                    } else {
                        I::ChevronRight
                    }))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.muted))
                            .child("SUPPORTING VERTICES"),
                    ),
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
            );

        let mut section = col().gap_2().child(toggle);
        if !open {
            return section;
        }
        for (idx, c) in vertices.iter().enumerate() {
            section = section.child(self.render_change_card(idx, c, true, locale, cx));
        }
        section
    }
}
