use super::{
    Catlas,
    ui::{Theme, button, col, label, row},
};
use crate::icons::IconName as I;
use catlas_core::{
    CATEGORIES, Category, Entity as FeatureEntity, FEATURES, Feature, Field, FieldKind, Id, Kind,
    Tags, parse_hex_color,
};
use gpui::{
    Anchor, AppContext as _, Context, Div, Focusable as _, FontWeight, InteractiveElement,
    MouseButton, ParentElement, SharedString, Styled, Subscription, Window, div,
    prelude::FluentBuilder, px, rgb,
};
use gpui_kit::component::{
    Disableable as _, Sizable as _,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
    menu::{DropdownMenu, PopupMenuItem},
};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum InspectorTarget {
    #[default]
    Idle,
    Draw(Kind),
    Entity(Id),
}

struct BoundInput {
    state: gpui::Entity<InputState>,
    _sub: Subscription,
}

pub(super) struct InspectorState {
    target: InspectorTarget,
    synced_feature_id: Option<String>,
    synced_tags: Tags,
    synced_y: Option<f64>,
    picking_feature: bool,
    editing_generic: bool,
    tags_open: bool,
    search: gpui::Entity<InputState>,
    field_inputs: BTreeMap<String, BoundInput>,
    height_input: Option<BoundInput>,
    tag_inputs: BTreeMap<String, BoundInput>,
    new_tag_key: gpui::Entity<InputState>,
    new_tag_value: gpui::Entity<InputState>,
    _base_subscriptions: Vec<Subscription>,
}

impl InspectorState {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Catlas>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search features…"));
        let new_tag_key = cx.new(|cx| InputState::new(window, cx).placeholder("key"));
        let new_tag_value = cx.new(|cx| InputState::new(window, cx).placeholder("value"));

        let search_sub = cx.subscribe_in(&search, window, |_, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        });
        let key_sub = cx.subscribe_in(&new_tag_key, window, |s, _, ev: &InputEvent, w, cx| {
            if matches!(ev, InputEvent::Change) {
                s.schedule_draft(cx);
            }
            if matches!(ev, InputEvent::PressEnter { .. }) {
                let value_empty = s.inspector.new_tag_value.read(cx).value().is_empty();
                if value_empty {
                    s.inspector
                        .new_tag_value
                        .update(cx, |input, cx| input.focus(w, cx));
                } else {
                    s.commit_new_tag(w, cx);
                }
            }
        });
        let val_sub = cx.subscribe_in(&new_tag_value, window, |s, _, ev: &InputEvent, w, cx| {
            if matches!(ev, InputEvent::Change) {
                s.schedule_draft(cx);
            }
            if matches!(ev, InputEvent::PressEnter { .. }) {
                s.commit_new_tag(w, cx);
            }
        });

        Self {
            target: InspectorTarget::Idle,
            synced_feature_id: None,
            synced_tags: Tags::new(),
            synced_y: None,
            picking_feature: false,
            editing_generic: false,
            tags_open: false,
            search,
            field_inputs: BTreeMap::new(),
            height_input: None,
            tag_inputs: BTreeMap::new(),
            new_tag_key,
            new_tag_value,
            _base_subscriptions: vec![search_sub, key_sub, val_sub],
        }
    }
}

pub(super) fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Node => "Point",
        Kind::Line => "Line",
        Kind::Area => "Area",
    }
}

pub(super) fn kind_icon(kind: Kind) -> I {
    match kind {
        Kind::Node => I::MapPin,
        Kind::Line => I::Route,
        Kind::Area => I::Pentagon,
    }
}

pub(super) fn feature_icon(feature: &Feature) -> I {
    match feature.id.as_str() {
        "portal.nether" => I::Sparkles,
        "building.generic" => I::Building2,
        "facility.automatic_storage" => I::Cpu,
        "facility.storage" => I::Warehouse,
        "facility.farm" => I::Wheat,
        "facility.tree_farm" => I::Trees,
        "place.base" => I::House,
        "transport.station" => I::TrainFront,
        "transport.subway_station" | "transport.subway" => I::TrainFrontTunnel,
        "transport.rail" => I::TrainTrack,
        _ => match feature.category.as_str() {
            "portal" => I::Sparkles,
            "building" => I::Building2,
            "facility" => I::Warehouse,
            "place" => I::House,
            "transport" => I::TrainFront,
            _ => feature
                .applies_to
                .first()
                .copied()
                .map_or(I::MapPin, kind_icon),
        },
    }
}

pub(super) fn icon_badge(t: &'static Theme, icon: I, size: f32) -> Div {
    div()
        .w(px(size))
        .h(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_lg()
        .bg(rgb(t.panel))
        .border_1()
        .border_color(rgb(t.line))
        .text_color(rgb(t.accent))
        .child(icon)
}

fn category_for(feature: &Feature) -> Option<&'static Category> {
    CATEGORIES.iter().find(|c| c.id == feature.category)
}

pub(super) fn format_y(y: f64) -> String {
    if y == 0.0 { "0".into() } else { y.to_string() }
}

impl Catlas {
    pub(super) fn sync_inspector(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected_entity = self
            .editor
            .selected
            .and_then(|id| self.editor.graph().0.get(&id).cloned());
        let current_target = if let Some(e) = &selected_entity {
            InspectorTarget::Entity(e.key())
        } else if let Some(kind) = self.editor.mode {
            InspectorTarget::Draw(kind)
        } else {
            InspectorTarget::Idle
        };

        let target_changed = current_target != self.inspector.target;
        if target_changed {
            self.inspector.target = current_target;
            self.inspector.picking_feature = false;
            self.inspector.editing_generic = false;
            self.inspector.tags_open = false;
            self.inspector.synced_feature_id = None;
            self.inspector.synced_tags.clear();
            self.inspector.synced_y = None;
            self.inspector.field_inputs.clear();
            self.inspector.height_input = None;
            self.inspector.tag_inputs.clear();
            self.inspector
                .search
                .update(cx, |input, cx| input.set_value("", window, cx));
            self.inspector
                .new_tag_key
                .update(cx, |input, cx| input.set_value("", window, cx));
            self.inspector
                .new_tag_value
                .update(cx, |input, cx| input.set_value("", window, cx));
        }

        let Some(entity) = selected_entity else {
            return;
        };
        let id = entity.key();
        let feature = entity.feature();
        let feature_id = feature.map(|f| f.id.clone());
        let feature_changed = target_changed || feature_id != self.inspector.synced_feature_id;
        let tags_changed = target_changed || entity.tags != self.inspector.synced_tags;
        let current_y = (entity.geometry_kind == Kind::Node).then_some(entity.geom.y);
        let y_changed = target_changed || current_y != self.inspector.synced_y;

        if !feature_changed && !tags_changed && !y_changed {
            return;
        }

        // 1. Sync preset field inputs (rebuild only when entity or matched feature changes)
        if feature_changed {
            self.rebuild_field_inputs(id, &entity, feature, window, cx);
        } else if let Some(f) = feature {
            for field in &f.editor.fields {
                if field.kind != FieldKind::Text {
                    continue;
                }
                let val = entity.tags.get(&field.tag).cloned().unwrap_or_default();
                let prev = self
                    .inspector
                    .synced_tags
                    .get(&field.tag)
                    .cloned()
                    .unwrap_or_default();
                if val != prev
                    && let Some(bound) = self.inspector.field_inputs.get(&field.tag)
                    && !bound.state.read(cx).focus_handle(cx).is_focused(window)
                {
                    bound.state.update(cx, |s, cx| s.set_value(val, window, cx));
                }
            }
        }

        // 2. Sync Node Height Y input
        if target_changed {
            if let Some(y) = current_y {
                self.inspector.height_input = Some(self.bind_height_input(id, y, window, cx));
            }
        } else if y_changed
            && let (Some(y), Some(bound)) = (current_y, &self.inspector.height_input)
            && !bound.state.read(cx).focus_handle(cx).is_focused(window)
        {
            bound
                .state
                .update(cx, |s, cx| s.set_value(format_y(y), window, cx));
        }

        // 3. Incrementally sync All tags inputs (never recreate unchanged rows)
        if tags_changed {
            self.inspector
                .tag_inputs
                .retain(|k, _| entity.tags.contains_key(k));
            for (k, v) in &entity.tags {
                if let Some(bound) = self.inspector.tag_inputs.get(k) {
                    let prev = self.inspector.synced_tags.get(k);
                    if prev != Some(v) && !bound.state.read(cx).focus_handle(cx).is_focused(window)
                    {
                        bound
                            .state
                            .update(cx, |s, cx| s.set_value(v.clone(), window, cx));
                    }
                } else {
                    let bound = self.bind_tag_input(id, k.clone(), v.clone(), window, cx);
                    self.inspector.tag_inputs.insert(k.clone(), bound);
                }
            }
        }

        // If user edited/deleted tags so the entity lost its feature while editing,
        // keep them in generic editor rather than abruptly jumping back to picker.
        if !target_changed && self.inspector.synced_feature_id.is_some() && feature_id.is_none() {
            self.inspector.editing_generic = true;
            self.inspector.tags_open = true;
        }
        // If a feature is assigned, leave generic-only mode.
        if feature_id.is_some() {
            self.inspector.editing_generic = false;
        }

        self.inspector.synced_feature_id = feature_id;
        self.inspector.synced_tags = entity.tags;
        self.inspector.synced_y = current_y;
    }

    fn rebuild_field_inputs(
        &mut self,
        id: Id,
        entity: &FeatureEntity,
        feature: Option<&'static Feature>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let locale = self.locale.clone();
        self.inspector.field_inputs.clear();
        let Some(f) = feature else {
            return;
        };
        for field in &f.editor.fields {
            if field.kind != FieldKind::Text {
                continue;
            }
            let tag = field.tag.clone();
            let current = entity.tags.get(&tag).cloned().unwrap_or_default();
            let placeholder = field.placeholder(&locale).unwrap_or_default().to_owned();
            let is_colour = tag == "colour";
            let state = cx.new(|cx| {
                let mut input = InputState::new(window, cx).default_value(current);
                if !placeholder.is_empty() {
                    input = input.placeholder(placeholder);
                }
                input
            });
            let commit_tag = tag.clone();
            let sub =
                cx.subscribe_in(
                    &state,
                    window,
                    move |s, input, ev: &InputEvent, w, cx| match ev {
                        InputEvent::Change => {
                            s.schedule_draft(cx);
                            if is_colour {
                                cx.notify();
                            }
                        }
                        InputEvent::Blur => {
                            let val = input.read(cx).value().to_string();
                            s.commit_tag_if_changed(id, &commit_tag, val, cx);
                        }
                        InputEvent::PressEnter { .. } => {
                            let val = input.read(cx).value().to_string();
                            s.commit_tag_if_changed(id, &commit_tag, val, cx);
                            s.focus.focus(w, cx);
                        }
                        _ => {}
                    },
                );
            self.inspector
                .field_inputs
                .insert(tag, BoundInput { state, _sub: sub });
        }
    }

    fn bind_height_input(
        &self,
        id: Id,
        y: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> BoundInput {
        let state = cx.new(|cx| InputState::new(window, cx).default_value(format_y(y)));
        let sub = cx.subscribe_in(
            &state,
            window,
            move |s, input, ev: &InputEvent, w, cx| match ev {
                InputEvent::Change => s.schedule_draft(cx),
                InputEvent::Blur => {
                    let raw = input.read(cx).value().to_string();
                    s.commit_height(id, &raw, Some((input.clone(), w)), cx);
                }
                InputEvent::PressEnter { .. } => {
                    let raw = input.read(cx).value().to_string();
                    s.commit_height(id, &raw, Some((input.clone(), w)), cx);
                    s.focus.focus(w, cx);
                }
                _ => {}
            },
        );
        BoundInput { state, _sub: sub }
    }

    fn bind_tag_input(
        &self,
        id: Id,
        key: String,
        val: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> BoundInput {
        let state = cx.new(|cx| InputState::new(window, cx).default_value(val));
        let sub = cx.subscribe_in(
            &state,
            window,
            move |s, input, ev: &InputEvent, w, cx| match ev {
                InputEvent::Change => s.schedule_draft(cx),
                InputEvent::Blur => {
                    let next = input.read(cx).value().to_string();
                    s.commit_tag_if_changed(id, &key, next, cx);
                }
                InputEvent::PressEnter { .. } => {
                    let next = input.read(cx).value().to_string();
                    s.commit_tag_if_changed(id, &key, next, cx);
                    s.focus.focus(w, cx);
                }
                _ => {}
            },
        );
        BoundInput { state, _sub: sub }
    }

    fn commit_tag_if_changed(&mut self, id: Id, key: &str, value: String, cx: &mut Context<Self>) {
        let Some(entity) = self.editor.graph().0.get(&id) else {
            return;
        };
        let current = entity.tags.get(key).map(String::as_str).unwrap_or("");
        if current == value {
            return;
        }
        self.tag(id, key.to_owned(), value, cx);
    }

    fn commit_height(
        &mut self,
        id: Id,
        raw: &str,
        reset: Option<(gpui::Entity<InputState>, &mut Window)>,
        cx: &mut Context<Self>,
    ) {
        let Some(entity) = self.editor.graph().0.get(&id) else {
            return;
        };
        let current = entity.geom.y;
        match raw.trim().parse::<f64>() {
            Ok(y) if y.is_finite() => {
                if (y - current).abs() > f64::EPSILON {
                    self.editor.edit(|g| {
                        if let Some(e) = g.0.get_mut(&id) {
                            e.geom.y = y;
                        }
                    });
                    self.changed(cx);
                }
            }
            _ => {
                self.status = "Height must be a number.".into();
                if let Some((input, window)) = reset {
                    input.update(cx, |s, cx| s.set_value(format_y(current), window, cx));
                }
                cx.notify();
            }
        }
    }

    fn commit_new_tag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.editor.selected else {
            return;
        };
        let key = self
            .inspector
            .new_tag_key
            .read(cx)
            .value()
            .trim()
            .to_owned();
        let val = self.inspector.new_tag_value.read(cx).value().to_string();
        if key.is_empty() || val.is_empty() {
            return;
        }
        self.tag(id, key, val, cx);
        self.inspector
            .new_tag_key
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.inspector
            .new_tag_value
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.focus.focus(window, cx);
    }

    /// Commit any uncommitted inline input edits before switching panels, selection, or undo/redo.
    pub(super) fn flush_inspector_drafts(&mut self, cx: &mut Context<Self>) {
        let InspectorTarget::Entity(id) = self.inspector.target else {
            return;
        };
        if !self.editor.graph().0.contains_key(&id) {
            return;
        }
        let field_drafts: Vec<(String, String)> = self
            .inspector
            .field_inputs
            .iter()
            .map(|(k, bound)| (k.clone(), bound.state.read(cx).value().to_string()))
            .collect();
        for (k, v) in field_drafts {
            let synced = self
                .inspector
                .synced_tags
                .get(&k)
                .map(String::as_str)
                .unwrap_or("");
            if v != synced {
                self.commit_tag_if_changed(id, &k, v, cx);
            }
        }
        let tag_drafts: Vec<(String, String)> = self
            .inspector
            .tag_inputs
            .iter()
            .map(|(k, bound)| (k.clone(), bound.state.read(cx).value().to_string()))
            .collect();
        for (k, v) in tag_drafts {
            let synced = self
                .inspector
                .synced_tags
                .get(&k)
                .map(String::as_str)
                .unwrap_or("");
            if v != synced {
                self.commit_tag_if_changed(id, &k, v, cx);
            }
        }
        if let Some(bound) = &self.inspector.height_input {
            let raw = bound.state.read(cx).value().to_string();
            if let Some(synced) = self.inspector.synced_y
                && raw.trim() != format_y(synced)
            {
                self.commit_height(id, &raw, None, cx);
            }
        }
    }

    pub(super) fn render_inspector(&self, cx: &mut Context<Self>) -> Div {
        if self.view_mode == super::ViewMode::BlueMap3D || self.user.is_none() {
            return self.render_readonly_inspector(cx);
        }
        let item = self
            .editor
            .selected
            .and_then(|id| self.editor.graph().0.get(&id));
        if let Some(e) = item {
            let feature = e.feature();
            let show_picker = self.inspector.picking_feature
                || (feature.is_none() && !self.inspector.editing_generic);
            if show_picker {
                self.render_feature_picker(e, feature, cx)
            } else {
                self.render_feature_editor(e, feature, cx)
            }
        } else if let Some(kind) = self.editor.mode {
            self.render_draw_mode(kind, cx)
        } else {
            self.render_idle_inspector(cx)
        }
    }

    fn render_readonly_inspector(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let Some(e) = self
            .editor
            .selected
            .and_then(|id| self.editor.graph().0.get(&id))
        else {
            return col()
                .gap_3()
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Inspector"),
                )
                .child(
                    col()
                        .gap_2()
                        .p_3()
                        .rounded_lg()
                        .bg(rgb(t.control))
                        .border_1()
                        .border_color(rgb(t.line))
                        .child(label(
                            t,
                            "Click a marker, line, or area on the 3D map to inspect its details.",
                        )),
                );
        };

        let feature = e.feature();
        let icon = feature
            .map(feature_icon)
            .unwrap_or_else(|| kind_icon(e.geometry_kind));
        let title = e
            .tags
            .get("name")
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                feature
                    .and_then(|f| {
                        f.display_name
                            .get(&self.locale)
                            .or_else(|| f.display_name.values().next())
                    })
                    .cloned()
            })
            .unwrap_or_else(|| kind_name(e.geometry_kind).to_owned());
        let subtitle = format!("{} #{}", kind_name(e.geometry_kind), e.id);

        let mut panel = col()
            .gap_3()
            .child(
                row()
                    .justify_between()
                    .items_center()
                    .child(
                        row()
                            .gap_2p5()
                            .min_w_0()
                            .child(icon_badge(t, icon, 32.))
                            .child(
                                col()
                                    .gap_0p5()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .truncate()
                                            .text_base()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(title),
                                    )
                                    .child(label(t, subtitle)),
                            ),
                    )
                    .child(
                        Button::new("close-readonly-inspector")
                            .icon(I::X)
                            .w(px(28.))
                            .h(px(28.))
                            .ghost()
                            .tooltip("Close")
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.editor.selected = None;
                                s.sync_bluemap_overlay(cx);
                                cx.notify();
                            })),
                    ),
            )
            .child(
                col()
                    .gap_1()
                    .p_3()
                    .rounded_lg()
                    .bg(rgb(t.control))
                    .border_1()
                    .border_color(rgb(t.line))
                    .child(label(t, "COORDINATES"))
                    .child(div().text_xs().text_color(rgb(t.text)).child(
                        if e.geometry_kind == Kind::Node {
                            format!(
                                "X {:.1}  Y {}  Z {:.1}",
                                e.geom.x,
                                format_y(e.geom.y),
                                e.geom.z
                            )
                        } else {
                            format!("{} vertices", e.node_refs.len())
                        },
                    )),
            );

        if !e.tags.is_empty() {
            let mut tags_box = col()
                .gap_1p5()
                .p_3()
                .rounded_lg()
                .bg(rgb(t.control))
                .border_1()
                .border_color(rgb(t.line))
                .child(label(t, "TAGS"));
            for (k, v) in &e.tags {
                tags_box = tags_box.child(
                    row()
                        .justify_between()
                        .gap_2()
                        .child(div().text_xs().text_color(rgb(t.muted)).child(k.clone()))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(t.text))
                                .child(v.clone()),
                        ),
                );
            }
            panel = panel.child(tags_box);
        }

        if self.user.is_some() && self.view_mode == super::ViewMode::BlueMap3D {
            panel = panel.child(
                Button::new("switch-to-2d-edit")
                    .icon(I::Pencil)
                    .label("Switch to 2D to edit")
                    .h(px(34.))
                    .primary()
                    .on_click(cx.listener(|s, _, _, cx| {
                        if !s.busy {
                            s.set_view_mode(super::ViewMode::Tiles2D, cx);
                        }
                    })),
            );
        }

        panel
    }

    fn render_idle_inspector(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let mut panel = col()
            .gap_3()
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Inspector"),
            )
            .child(
                col()
                    .gap_2()
                    .p_3()
                    .rounded_lg()
                    .bg(rgb(t.control))
                    .border_1()
                    .border_color(rgb(t.line))
                    .child(
                        row()
                            .gap_2()
                            .child(div().text_color(rgb(t.accent)).child(I::MousePointer2))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Select a feature"),
                            ),
                    )
                    .child(label(
                        t,
                        "Click a point, line or area on the map to edit its details.",
                    )),
            )
            .child(label(t, "DRAW").mt_2());

        let mut draw_list = col()
            .gap_0()
            .rounded_lg()
            .border_1()
            .border_color(rgb(t.line))
            .bg(rgb(t.control))
            .overflow_hidden();

        for (idx, (name, key, icon)) in [
            ("Point", "1", I::MapPin),
            ("Line", "2", I::Route),
            ("Area", "3", I::Pentagon),
        ]
        .into_iter()
        .enumerate()
        {
            draw_list = draw_list.child(
                div()
                    .id(("idle-draw", idx))
                    .when(idx > 0, |d| d.border_t_1().border_color(rgb(t.line)))
                    .px_3()
                    .py_2()
                    .flex()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .hover(move |d| d.bg(rgb(t.hover)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, _, cx| s.command(key, cx)),
                    )
                    .child(
                        row()
                            .gap_2()
                            .child(div().text_color(rgb(t.accent)).child(icon))
                            .child(name),
                    )
                    .child(
                        label(t, key)
                            .px_2()
                            .py_0p5()
                            .rounded_sm()
                            .bg(rgb(t.panel))
                            .border_1()
                            .border_color(rgb(t.line)),
                    ),
            );
        }

        panel = panel
            .child(draw_list)
            .child(label(t, "NAVIGATION").mt_2())
            .child(label(
                t,
                "Drag to pan. Scroll to zoom. Shift-scroll to pan.",
            ));
        panel
    }

    fn render_draw_mode(&self, kind: Kind, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let locale = &self.locale;
        let min_vertices = match kind {
            Kind::Node => 1,
            Kind::Line => 2,
            Kind::Area => 3,
        };
        let can_finish = self.editor.draft.len() >= min_vertices;
        let hint = match kind {
            Kind::Node => "Click on the map to place a point.",
            Kind::Line => "Click vertices on the map. Press Enter to finish.",
            Kind::Area => "Click the first vertex or press Enter to finish.",
        };

        let mut panel = col().gap_3().child(
            row()
                .gap_2p5()
                .child(icon_badge(t, kind_icon(kind), 32.))
                .child(
                    col()
                        .gap_0()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("Draw {}", kind_name(kind))),
                        )
                        .child(label(t, hint)),
                ),
        );

        let mut actions = row().gap_2();
        if kind != Kind::Node {
            actions = actions.child(
                button(cx, t, "Finish", true, |s, cx| s.command("enter", cx))
                    .flex_1()
                    .disabled(!can_finish),
            );
        }
        actions =
            actions.child(button(cx, t, "Cancel", false, |s, cx| s.command("escape", cx)).flex_1());
        panel = panel.child(actions).child(div().h(px(1.)).bg(rgb(t.line)));

        let chosen = self
            .editor
            .preset
            .and_then(|i| FEATURES.get(i))
            .filter(|f| f.applies_to.contains(&kind));

        if let Some(f) = chosen
            && !self.inspector.picking_feature
        {
            let cat = category_for(f).map(|c| c.label(locale)).unwrap_or_default();
            let sub = if cat.is_empty() {
                f.primary_tag_summary()
            } else {
                format!("{cat} · {}", f.primary_tag_summary())
            };
            panel = panel.child(label(t, "FEATURE TYPE")).child(
                col()
                    .gap_2p5()
                    .p_3()
                    .rounded_lg()
                    .bg(rgb(t.control))
                    .border_1()
                    .border_color(rgb(t.accent))
                    .child(
                        row()
                            .gap_2p5()
                            .child(icon_badge(t, feature_icon(f), 32.))
                            .child(
                                col()
                                    .gap_0()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .truncate()
                                            .child(f.label(locale).to_owned()),
                                    )
                                    .child(label(t, sub).truncate()),
                            )
                            .child(
                                Button::new("clear-draw-preset")
                                    .icon(I::X)
                                    .ghost()
                                    .w(px(28.))
                                    .h(px(28.))
                                    .tooltip("Clear feature type")
                                    .accessibility_label("Clear feature type")
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        s.editor.preset = None;
                                        s.inspector.picking_feature = false;
                                        s.changed(cx);
                                    })),
                            ),
                    )
                    .child(
                        Button::new("change-draw-preset")
                            .label("Change feature type")
                            .ghost()
                            .bg(rgb(t.panel))
                            .border_1()
                            .border_color(rgb(t.line))
                            .w_full()
                            .h(px(30.))
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.inspector.picking_feature = true;
                                cx.notify();
                            })),
                    ),
            );
        } else {
            panel = panel
                .child(
                    row()
                        .justify_between()
                        .child(label(t, "FEATURE TYPE (OPTIONAL)"))
                        .when(chosen.is_some(), |r| {
                            r.child(
                                Button::new("cancel-draw-pick")
                                    .label("Done")
                                    .ghost()
                                    .compact()
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        s.inspector.picking_feature = false;
                                        cx.notify();
                                    })),
                            )
                        }),
                )
                .child(self.render_feature_list(kind, chosen.map(|f| f.id.as_str()), cx));
        }

        panel
    }

    fn render_feature_picker(
        &self,
        e: &FeatureEntity,
        current: Option<&'static Feature>,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let kind = e.geometry_kind;
        let can_go_back = current.is_some() || self.inspector.editing_generic;

        let mut header = row().gap_2();
        if can_go_back {
            header = header.child(
                Button::new("picker-back")
                    .icon(I::ArrowLeft)
                    .ghost()
                    .bg(rgb(t.control))
                    .w(px(30.))
                    .h(px(30.))
                    .tooltip("Back")
                    .accessibility_label("Back")
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.inspector.picking_feature = false;
                        cx.notify();
                    })),
            );
        }
        header = header.child(
            col()
                .gap_0()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Select feature type"),
                )
                .child(label(t, format!("{} · #{}", kind_name(kind), e.id))),
        );

        let mut panel = col().gap_3().child(header).child(self.render_feature_list(
            kind,
            current.map(|f| f.id.as_str()),
            cx,
        ));

        // Escape hatch to edit raw tags without a preset
        if current.is_none() {
            let generic_title = format!("Generic {}", kind_name(kind));
            panel = panel
                .child(div().h(px(1.)).bg(rgb(t.line)))
                .child(
                    div()
                        .id("pick-generic-feature")
                        .px_2p5()
                        .py_2()
                        .rounded_lg()
                        .bg(rgb(t.control))
                        .border_1()
                        .border_color(rgb(t.line))
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .cursor_pointer()
                        .hover(move |d| d.bg(rgb(t.hover)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|s, _, _, cx| {
                                s.inspector.picking_feature = false;
                                s.inspector.editing_generic = true;
                                s.inspector.tags_open = true;
                                cx.notify();
                            }),
                        )
                        .child(icon_badge(t, kind_icon(kind), 28.))
                        .child(
                            col()
                                .gap_0()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .font_weight(FontWeight::MEDIUM)
                                        .truncate()
                                        .child(generic_title),
                                )
                                .child(label(t, "Edit tags without a preset").truncate()),
                        )
                        .child(div().text_color(rgb(t.muted)).child(I::ChevronRight)),
                )
                .child(
                    button(cx, t, "Delete feature", false, |s, cx| {
                        s.command("delete", cx)
                    })
                    .danger()
                    .icon(I::Trash),
                );
        }

        panel
    }

    fn render_feature_list(
        &self,
        kind: Kind,
        active_id: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let locale = &self.locale;
        let query = self.inspector.search.read(cx).value().to_string();

        let applicable: Vec<(usize, &'static Feature)> = FEATURES
            .iter()
            .enumerate()
            .filter(|(_, f)| f.applies_to.contains(&kind))
            .collect();

        let mut container = col().gap_2p5();
        if applicable.len() > 1 {
            container = container.child(
                Input::new(&self.inspector.search)
                    .small()
                    .cleanable(true)
                    .prefix(div().text_color(rgb(t.muted)).child(I::Search)),
            );
        }

        let matched: Vec<(usize, &'static Feature)> = applicable
            .into_iter()
            .filter(|(_, f)| f.matches_query(&query, category_for(f)))
            .collect();

        if matched.is_empty() {
            return container.child(
                col()
                    .items_center()
                    .gap_1()
                    .py_5()
                    .px_3()
                    .rounded_lg()
                    .bg(rgb(t.control))
                    .border_1()
                    .border_color(rgb(t.line))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child("No matching features"),
                    )
                    .child(label(t, "Try another keyword or clear search.")),
            );
        }

        let mut rendered_any_group = false;
        for category in CATEGORIES.iter() {
            let group_items: Vec<(usize, &'static Feature)> = matched
                .iter()
                .copied()
                .filter(|(_, f)| f.category == category.id)
                .collect();
            if group_items.is_empty() {
                continue;
            }
            rendered_any_group = true;
            container = container.child(self.render_feature_group(
                category.label(locale).to_owned(),
                &group_items,
                active_id,
                cx,
            ));
        }

        let uncategorized: Vec<(usize, &'static Feature)> = matched
            .iter()
            .copied()
            .filter(|(_, f)| category_for(f).is_none())
            .collect();
        if !uncategorized.is_empty() || !rendered_any_group {
            container = container.child(self.render_feature_group(
                "Other".into(),
                &uncategorized,
                active_id,
                cx,
            ));
        }

        container
    }

    fn render_feature_group(
        &self,
        title: String,
        items: &[(usize, &'static Feature)],
        active_id: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let locale = &self.locale;
        let mut list = col()
            .gap_0()
            .rounded_lg()
            .border_1()
            .border_color(rgb(t.line))
            .bg(rgb(t.control))
            .overflow_hidden();

        for (pos, &(idx, f)) in items.iter().enumerate() {
            let is_active = active_id == Some(f.id.as_str());
            let name = f.label(locale).to_owned();
            let sub = f.primary_tag_summary();
            list = list.child(
                div()
                    .id(("feature-item", idx))
                    .when(pos > 0, |d| d.border_t_1().border_color(rgb(t.line)))
                    .when(is_active, |d| d.bg(rgb(t.hover)))
                    .px_2p5()
                    .py_2()
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .cursor_pointer()
                    .hover(move |d| d.bg(rgb(t.hover)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, w, cx| {
                            if s.busy {
                                return;
                            }
                            if let Some(id) = s.editor.selected {
                                s.editor.edit(|g| {
                                    if let Some(entity) = g.0.get_mut(&id) {
                                        entity.assign(f);
                                    }
                                });
                                s.inspector.picking_feature = false;
                                s.inspector.editing_generic = false;
                                s.changed(cx);
                            } else {
                                s.editor.preset = Some(idx);
                                s.inspector.picking_feature = false;
                                s.changed(cx);
                            }
                            s.focus.focus(w, cx);
                        }),
                    )
                    .child(icon_badge(t, feature_icon(f), 28.))
                    .child(
                        col()
                            .gap_0()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .font_weight(if is_active {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .truncate()
                                    .child(name),
                            )
                            .child(label(t, sub).truncate()),
                    )
                    .child(
                        div()
                            .text_color(rgb(if is_active { t.accent } else { t.muted }))
                            .child(if is_active { I::Check } else { I::ChevronRight }),
                    ),
            );
        }

        col()
            .gap_1p5()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(t.muted))
                    .child(title),
            )
            .child(list)
    }

    fn render_feature_editor(
        &self,
        e: &FeatureEntity,
        feature: Option<&'static Feature>,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let locale = &self.locale;
        let id = e.key();

        let type_name = feature
            .map(|f| f.label(locale).to_owned())
            .unwrap_or_else(|| format!("Generic {}", kind_name(e.geometry_kind)));
        let custom_name = e.tags.get("name").filter(|s| !s.is_empty()).cloned();
        let (title, subtitle) = if let Some(name) = custom_name {
            (name, format!("{type_name} · #{}", e.id))
        } else {
            (
                type_name,
                format!("{} · #{}", kind_name(e.geometry_kind), e.id),
            )
        };
        let icon = feature.map_or_else(|| kind_icon(e.geometry_kind), feature_icon);

        // 1. Feature header card (clicking Change switches to Feature Picker)
        let header_card = row()
            .p_3()
            .gap_2p5()
            .rounded_lg()
            .bg(rgb(t.control))
            .border_1()
            .border_color(rgb(t.line))
            .child(icon_badge(t, icon, 34.))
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
            )
            .child(
                Button::new("change-feature-type")
                    .label(if feature.is_some() { "Change" } else { "Type" })
                    .ghost()
                    .bg(rgb(t.panel))
                    .border_1()
                    .border_color(rgb(t.line))
                    .compact()
                    .on_click(cx.listener(|s, _, w, cx| {
                        s.flush_inspector_drafts(cx);
                        s.inspector.picking_feature = true;
                        s.inspector
                            .search
                            .update(cx, |input, cx| input.set_value("", w, cx));
                        cx.notify();
                    })),
            );

        let mut panel = col().gap_3().child(header_card);

        // 2. Preset Fields section
        if let Some(f) = feature
            && !f.editor.fields.is_empty()
        {
            let mut fields_col = col().gap_2p5().child(label(t, "FIELDS"));
            for field in &f.editor.fields {
                fields_col = fields_col.child(self.render_preset_field(e, field, cx));
            }
            panel = panel.child(fields_col);
        }

        // 3. Geometry section
        panel = panel.child(self.render_geometry_section(e, cx));

        // 4. Collapsible All tags section
        panel = panel.child(self.render_all_tags_section(e, cx));

        // 5. Delete button
        panel = panel.child(div().h(px(1.)).bg(rgb(t.line)).my_1()).child(
            button(cx, t, "Delete feature", false, |s, cx| {
                s.command("delete", cx)
            })
            .danger()
            .icon(I::Trash),
        );

        let _ = id;
        panel
    }

    fn render_preset_field(
        &self,
        e: &FeatureEntity,
        field: &'static Field,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let locale = &self.locale;
        let id = e.key();
        let current = e.tags.get(&field.tag).cloned().unwrap_or_default();
        let missing = field.required && current.is_empty();
        let danger = rgb(if self.light { 0xad2537 } else { 0xff968b });

        let field_label = row()
            .justify_between()
            .child(
                row()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(t.text))
                            .child(field.label(locale).to_owned()),
                    )
                    .when(field.required, |r| {
                        r.child(div().text_xs().text_color(danger).child("*"))
                    }),
            )
            .when(missing, |r| {
                r.child(div().text_xs().text_color(danger).child("Required"))
            });

        let control = match field.kind {
            FieldKind::Text => {
                if let Some(bound) = self.inspector.field_inputs.get(&field.tag) {
                    let mut input = Input::new(&bound.state).small().disabled(self.busy);
                    if field.tag == "colour" {
                        let draft = bound.state.read(cx).value().to_string();
                        let parsed = parse_hex_color(&draft);
                        let swatch = div()
                            .w(px(14.))
                            .h(px(14.))
                            .rounded_sm()
                            .border_1()
                            .border_color(rgb(t.line))
                            .when_some(parsed, |d, color| d.bg(rgb(color)))
                            .when(parsed.is_none(), |d| d.bg(rgb(t.control)));
                        input = input.prefix(swatch);
                    }
                    div().child(input)
                } else {
                    div()
                }
            }
            FieldKind::Select => {
                let entity = cx.entity().downgrade();
                let tag = field.tag.clone();
                let locale_owned = self.locale.clone();
                let current_val = current.clone();
                let display = if current.is_empty() {
                    SharedString::from("Not set")
                } else if let Some(opt) = field.options.iter().find(|o| o.value == current) {
                    SharedString::from(opt.label(locale).to_owned())
                } else {
                    SharedString::from(format!("{current} (custom)"))
                };
                let is_unset = current.is_empty();
                div().child(
                    Button::new(format!("select-field-{}", field.tag))
                        .w_full()
                        .h(px(32.))
                        .justify_between()
                        .ghost()
                        .bg(rgb(t.control))
                        .border_1()
                        .border_color(if missing { danger } else { rgb(t.line) })
                        .text_color(rgb(if is_unset { t.muted } else { t.text }))
                        .label(display)
                        .dropdown_caret(true)
                        .disabled(self.busy)
                        .dropdown_menu_with_anchor(Anchor::BottomLeft, move |mut menu, _, _| {
                            menu = menu.min_w(px(220.)).max_h(px(260.)).scrollable(true);
                            if field.allow_unset {
                                let entity = entity.clone();
                                let tag = tag.clone();
                                menu = menu
                                    .item(
                                        PopupMenuItem::new("Not set")
                                            .checked(current_val.is_empty())
                                            .on_click(move |_, _, cx| {
                                                let _ = entity.update(cx, |s, cx| {
                                                    if !s.busy {
                                                        s.tag(id, tag.clone(), String::new(), cx);
                                                    }
                                                });
                                            }),
                                    )
                                    .separator();
                            }
                            let known = field.options.iter().any(|o| o.value == current_val);
                            if !current_val.is_empty() && !known {
                                menu = menu.item(
                                    PopupMenuItem::new(format!("{current_val} (custom)"))
                                        .checked(true)
                                        .disabled(true),
                                );
                            }
                            for opt in &field.options {
                                let entity = entity.clone();
                                let tag = tag.clone();
                                let val = opt.value.clone();
                                let checked = current_val == opt.value;
                                menu = menu.item(
                                    PopupMenuItem::new(opt.label(&locale_owned).to_owned())
                                        .checked(checked)
                                        .on_click(move |_, _, cx| {
                                            let _ = entity.update(cx, |s, cx| {
                                                if !s.busy {
                                                    s.tag(id, tag.clone(), val.clone(), cx);
                                                }
                                            });
                                        }),
                                );
                            }
                            menu
                        }),
                )
            }
        };

        col().gap_1().child(field_label).child(control)
    }

    fn render_geometry_section(&self, e: &FeatureEntity, _cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let mut section = col().gap_2().child(label(t, "GEOMETRY"));
        match e.geometry_kind {
            Kind::Node => {
                let coords = row()
                    .gap_2()
                    .child(
                        row()
                            .flex_1()
                            .justify_between()
                            .px_2p5()
                            .py_1p5()
                            .rounded_md()
                            .bg(rgb(t.control))
                            .child(label(t, "X"))
                            .child(div().text_xs().child(format!("{}", e.geom.x))),
                    )
                    .child(
                        row()
                            .flex_1()
                            .justify_between()
                            .px_2p5()
                            .py_1p5()
                            .rounded_md()
                            .bg(rgb(t.control))
                            .child(label(t, "Z"))
                            .child(div().text_xs().child(format!("{}", e.geom.z))),
                    );
                section = section.child(coords);
                if let Some(bound) = &self.inspector.height_input {
                    section = section.child(
                        row()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(64.))
                                    .flex_none()
                                    .text_xs()
                                    .text_color(rgb(t.muted))
                                    .child("Height Y"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&bound.state).small().disabled(self.busy)),
                            ),
                    );
                }
            }
            Kind::Line => {
                section = section.child(label(
                    t,
                    "Right-click another line to join, or an interior vertex to split.",
                ));
            }
            Kind::Area => {
                let vertices = e.node_refs.len().saturating_sub(1);
                section = section.child(label(t, format!("{vertices} vertices")));
            }
        }

        section
    }

    fn render_all_tags_section(&self, e: &FeatureEntity, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let id = e.key();
        let open = self.inspector.tags_open || self.inspector.editing_generic;
        let count = e.tags.len();

        let toggle = div()
            .id("toggle-all-tags")
            .py_1()
            .flex()
            .items_center()
            .justify_between()
            .cursor_pointer()
            .hover(move |d| d.text_color(rgb(t.text)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    if !s.inspector.editing_generic {
                        s.inspector.tags_open = !s.inspector.tags_open;
                        cx.notify();
                    }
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
                    .child(div().text_color(rgb(t.muted)).child(I::Tags))
                    .child(label(t, "ALL TAGS")),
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

        let mut table = col()
            .gap_0()
            .rounded_lg()
            .border_1()
            .border_color(rgb(t.line))
            .bg(rgb(t.panel))
            .overflow_hidden();

        if e.tags.is_empty() {
            table = table.child(
                div()
                    .px_3()
                    .py_2p5()
                    .bg(rgb(t.control))
                    .child(label(t, "No tags yet.")),
            );
        } else {
            for (idx, k) in e.tags.keys().enumerate() {
                let delete_key = k.clone();
                let val_el = self.inspector.tag_inputs.get(k).map(|bound| {
                    Input::new(&bound.state)
                        .small()
                        .appearance(false)
                        .disabled(self.busy)
                });
                table = table.child(
                    row()
                        .gap_0()
                        .when(idx > 0, |r| r.border_t_1().border_color(rgb(t.line)))
                        .child(
                            div()
                                .w(px(88.))
                                .flex_none()
                                .h(px(32.))
                                .px_2()
                                .flex()
                                .items_center()
                                .bg(rgb(t.control))
                                .border_r_1()
                                .border_color(rgb(t.line))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(t.muted))
                                        .truncate()
                                        .child(k.clone()),
                                ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .px_1p5()
                                .when_some(val_el, |d, el| d.child(el)),
                        )
                        .child(
                            Button::new(format!("delete-tag-{k}"))
                                .icon(I::X)
                                .ghost()
                                .w(px(28.))
                                .h(px(28.))
                                .tooltip(format!("Remove {k}"))
                                .accessibility_label(format!("Remove {k}"))
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    if !s.busy {
                                        s.tag(id, delete_key.clone(), String::new(), cx);
                                    }
                                })),
                        ),
                );
            }
        }

        // Inline "+ Add tag" row
        let add_row = row()
            .gap_0()
            .border_t_1()
            .border_color(rgb(t.line))
            .bg(rgb(t.control))
            .child(
                div()
                    .w(px(88.))
                    .flex_none()
                    .px_1p5()
                    .border_r_1()
                    .border_color(rgb(t.line))
                    .child(
                        Input::new(&self.inspector.new_tag_key)
                            .small()
                            .appearance(false)
                            .disabled(self.busy),
                    ),
            )
            .child(
                div().flex_1().min_w_0().px_1p5().child(
                    Input::new(&self.inspector.new_tag_value)
                        .small()
                        .appearance(false)
                        .disabled(self.busy),
                ),
            )
            .child(
                Button::new("add-tag-submit")
                    .icon(I::Plus)
                    .ghost()
                    .w(px(28.))
                    .h(px(28.))
                    .tooltip("Add tag")
                    .accessibility_label("Add tag")
                    .on_click(cx.listener(|s, _, w, cx| {
                        if !s.busy {
                            s.commit_new_tag(w, cx);
                        }
                    })),
            );

        table = table.child(add_row);
        section = section.child(table);
        section
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize, PartialEq)]
pub(super) struct PendingInputs {
    fields: Tags,
    tags: Tags,
    height: Option<String>,
    key: String,
    value: String,
    generic: bool,
    open: bool,
}
impl Catlas {
    pub(super) fn pending_inputs(&self, cx: &gpui::App) -> PendingInputs {
        let i = &self.inspector;
        if !matches!(i.target, InspectorTarget::Entity(id) if Some(id)==self.editor.selected) {
            return PendingInputs::default();
        }
        let changed = |inputs: &BTreeMap<String, BoundInput>| {
            inputs
                .iter()
                .filter_map(|(k, b)| {
                    let v = b.state.read(cx).value().to_string();
                    (v != i.synced_tags.get(k).map(String::as_str).unwrap_or(""))
                        .then(|| (k.clone(), v))
                })
                .collect()
        };
        let mut values = PendingInputs {
            fields: changed(&i.field_inputs),
            tags: changed(&i.tag_inputs),
            height: i
                .height_input
                .as_ref()
                .map(|b| b.state.read(cx).value().to_string())
                .filter(|v| Some(v.clone()) != i.synced_y.map(format_y)),
            key: i.new_tag_key.read(cx).value().to_string(),
            value: i.new_tag_value.read(cx).value().to_string(),
            ..Default::default()
        };
        if values != PendingInputs::default() {
            values.generic = i.editing_generic;
            values.open = i.tags_open;
        }
        values
    }
    pub(super) fn restore_inputs(
        &mut self,
        values: PendingInputs,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let i = &mut self.inspector;
        i.editing_generic = values.generic;
        i.tags_open = values.open;
        for (inputs, saved) in [
            (&i.field_inputs, values.fields),
            (&i.tag_inputs, values.tags),
        ] {
            for (k, v) in saved {
                if let Some(b) = inputs.get(&k) {
                    b.state.update(cx, |s, cx| s.set_value(v, window, cx));
                }
            }
        }
        if let (Some(b), Some(v)) = (&i.height_input, values.height) {
            b.state.update(cx, |s, cx| s.set_value(v, window, cx));
        }
        i.new_tag_key
            .update(cx, |s, cx| s.set_value(values.key, window, cx));
        i.new_tag_value
            .update(cx, |s, cx| s.set_value(values.value, window, cx));
    }
}
