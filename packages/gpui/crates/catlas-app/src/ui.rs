use super::*;
use gpui::{
    Anchor, BoxShadow, Div, FontWeight, KeyDownEvent, MouseButton, MouseMoveEvent, SharedString,
    Stateful, div, hsla, point, px, rgb, rgba,
};

use crate::icons::IconName as I;
use gpui_kit::component::{
    Disableable as _, Theme as KitTheme, ThemeMode, WindowExt as _,
    button::{Button, ButtonVariants},
    menu::{DropdownMenu, PopupMenuItem},
};
pub(super) fn apply_theme(light: bool, cx: &mut App) {
    KitTheme::change(
        if light {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        },
        None,
        cx,
    );
    let t = if light { &LIGHT } else { &DARK };
    KitTheme::update(cx, |kit| {
        let primary_fg = rgb(if light { 0xffffff } else { 0x0d3027 }).into();
        let primary_hover = rgb(if light { 0x086853 } else { 0x95f1cf }).into();
        let primary_active = rgb(if light { 0x065644 } else { 0x50cfa5 }).into();
        kit.colors.primary = rgb(t.accent).into();
        kit.colors.primary_foreground = primary_fg;
        kit.colors.primary_hover = primary_hover;
        kit.colors.primary_active = primary_active;
        kit.colors.button_primary = rgb(t.accent).into();
        kit.colors.button_primary_foreground = primary_fg;
        kit.colors.button_primary_hover = primary_hover;
        kit.colors.button_primary_active = primary_active;
        kit.colors.accent = rgb(t.hover).into();
        kit.colors.accent_foreground = rgb(t.text).into();
        kit.colors.popover = rgb(t.panel).into();
        kit.colors.popover_foreground = rgb(t.text).into();
        kit.colors.border = rgb(t.line).into();
        kit.colors.input = rgb(t.line).into();
        kit.colors.ring = rgb(t.accent).into();
        kit.colors.background = rgb(t.panel).into();
        kit.colors.secondary = rgb(t.control).into();
        kit.colors.secondary_hover = rgb(t.hover).into();
        kit.colors.secondary_foreground = rgb(t.text).into();
        kit.colors.list_hover = rgb(t.hover).into();
        kit.colors.muted_foreground = rgb(t.muted).into();
        kit.colors.switch = rgb(if light { 0xc3d3da } else { 0x455464 }).into();
        kit.colors.switch_thumb = rgb(if light { 0xffffff } else { 0x101317 }).into();
    });
}

pub(super) struct Theme {
    pub(super) bg: u32,
    pub(super) panel: u32,
    pub(super) text: u32,
    pub(super) muted: u32,
    pub(super) control: u32,
    pub(super) hover: u32,
    pub(super) line: u32,
    pub(super) accent: u32,
}
pub(super) const DARK: Theme = Theme {
    bg: 0x101317,
    panel: 0x191e24,
    text: 0xe7eff7,
    muted: 0xa3b4c7,
    control: 0x252c34,
    hover: 0x364351,
    line: 0x303940,
    accent: 0x6ee5ba,
};
pub(super) const LIGHT: Theme = Theme {
    bg: 0xe9eff2,
    panel: 0xffffff,
    text: 0x162932,
    muted: 0x4f6670,
    control: 0xecf2f4,
    hover: 0xdce6eb,
    line: 0xd5e1e5,
    accent: 0x087761,
};

pub(super) fn row() -> Div {
    div().flex().items_center().gap_2()
}
pub(super) fn col() -> Div {
    div().flex().flex_col().gap_2()
}
fn header_group() -> Div {
    div().flex().items_center().gap_1()
}
fn header_divider(t: &'static Theme) -> Div {
    div().w(px(1.)).h(px(18.)).mx_1().bg(rgb(t.line))
}
pub(super) fn label(t: &'static Theme, text: impl Into<SharedString>) -> Div {
    div().text_xs().text_color(rgb(t.muted)).child(text.into())
}
pub(super) fn floating_shadow(light: bool) -> Vec<BoxShadow> {
    if light {
        vec![
            BoxShadow {
                color: hsla(200. / 360., 0.25, 0.14, 0.12),
                offset: point(px(0.), px(6.)),
                blur_radius: px(16.),
                spread_radius: px(-4.),
                inset: false,
            },
            BoxShadow {
                color: hsla(200. / 360., 0.25, 0.14, 0.08),
                offset: point(px(0.), px(1.)),
                blur_radius: px(3.),
                spread_radius: px(0.),
                inset: false,
            },
        ]
    } else {
        vec![
            BoxShadow {
                color: hsla(0., 0., 0., 0.42),
                offset: point(px(0.), px(8.)),
                blur_radius: px(20.),
                spread_radius: px(-4.),
                inset: false,
            },
            BoxShadow {
                color: hsla(0., 0., 0., 0.28),
                offset: point(px(0.), px(1.)),
                blur_radius: px(3.),
                spread_radius: px(0.),
                inset: false,
            },
        ]
    }
}
fn floating_surface(id: &'static str, t: &'static Theme, light: bool) -> Stateful<Div> {
    let surface_bg = if light { 0xfffffff2 } else { 0x191e24f0 };
    div()
        .id(id)
        .bg(rgba(surface_bg))
        .border_1()
        .border_color(rgb(t.line))
        .shadow(floating_shadow(light))
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
        .on_scroll(|_, _, cx| cx.stop_propagation())
}
pub(super) fn brand_mark(t: &'static Theme, light: bool, show_label: bool) -> Div {
    let badge_bg = if light { 0x0877611a } else { 0x6ee5ba1c };
    let badge_border = if light { 0x08776138 } else { 0x6ee5ba38 };
    row()
        .gap_2()
        .child(
            div()
                .w(px(28.))
                .h(px(28.))
                .flex_none()
                .rounded_lg()
                .bg(rgba(badge_bg))
                .border_1()
                .border_color(rgba(badge_border))
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(t.accent))
                .child(I::Map),
        )
        .when(show_label, |r| {
            r.child(
                div()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(t.text))
                    .child("Catlas"),
            )
        })
}
pub(super) fn app_header(t: &'static Theme, left: Div, right: Div) -> Div {
    row()
        .flex_none()
        .w_full()
        .h(px(52.))
        .px_3()
        .gap_2()
        .bg(rgb(t.panel))
        .border_b_1()
        .border_color(rgb(t.line))
        .child(left.flex_1().min_w_0())
        .child(right.flex_none())
}
pub(super) fn button(
    cx: &mut Context<Catlas>,
    t: &'static Theme,
    title: impl Into<SharedString>,
    active: bool,
    run: impl Fn(&mut Catlas, &mut Context<Catlas>) + 'static,
) -> Button {
    let title = title.into();
    let btn = Button::new(title.clone()).label(title).h(px(36.));
    let btn = if active {
        btn.primary()
    } else {
        btn.ghost().bg(rgb(t.control))
    };
    btn.on_click(cx.listener(move |s, _, _, cx| {
        if !s.busy {
            run(s, cx);
            cx.notify()
        }
    }))
}
impl Catlas {
    pub(super) fn theme(&self) -> &'static Theme {
        if self.light { &LIGHT } else { &DARK }
    }
    pub(super) fn sidebar_width(&self, width: f32, compact: bool) -> f32 {
        if compact {
            self.sidebar.min((width - 24.).max(0.))
        } else {
            self.sidebar.min((width - 240.).max(208.))
        }
    }
    pub(super) fn header_utilities(
        &self,
        primary_signin: bool,
        hide_theme: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let theme_label = if self.light {
            "Switch to dark theme"
        } else {
            "Switch to light theme"
        };
        let mut controls = header_group();
        if self.offline {
            controls = controls.child(
                row()
                    .h(px(26.))
                    .px_2()
                    .mr_1()
                    .gap_1p5()
                    .rounded_full()
                    .bg(rgb(t.control))
                    .border_1()
                    .border_color(rgb(t.line))
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(t.accent))
                    .child(div().w(px(6.)).h(px(6.)).rounded_full().bg(rgb(t.accent)))
                    .child("Offline"),
            );
        }
        if !hide_theme {
            controls = controls.child(
                Button::new("theme-toggle")
                    .icon(if self.light { I::Moon } else { I::Sun })
                    .w(px(32.))
                    .h(px(32.))
                    .ghost()
                    .tooltip(theme_label)
                    .accessibility_label(theme_label)
                    .on_click(cx.listener(|s, _, _, cx| {
                        if !s.busy {
                            s.set_theme(!s.light, cx);
                        }
                    })),
            );
        }
        let settings_btn = {
            let btn = Button::new("open-settings")
                .icon(I::Settings)
                .w(px(32.))
                .h(px(32.))
                .toggled(self.settings.open)
                .accessibility_label("Settings")
                .tooltip("Settings")
                .on_click(cx.listener(|s, _, w, cx| {
                    if !s.busy {
                        s.toggle_settings(w, cx);
                    }
                }));
            if self.settings.open {
                btn.primary()
            } else {
                btn.ghost()
            }
        };
        controls = controls.child(settings_btn);
        if self.standalone || self.offline {
            return controls;
        }
        if let Some(user) = &self.user {
            let name = user.username.clone();
            let busy = self.busy;
            let entity = cx.entity().downgrade();
            controls = controls.child(
                Button::new("account-menu")
                    .icon(I::UserRoundCheck)
                    .w(px(32.))
                    .h(px(32.))
                    .ghost()
                    .bg(rgb(t.control))
                    .border_1()
                    .border_color(rgb(t.line))
                    .tooltip(format!("Signed in as {name}"))
                    .accessibility_label(format!("Account menu for {name}"))
                    .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                        let entity = entity.clone();
                        let edit = entity.clone();
                        menu.min_w(px(224.))
                            .max_w(px(280.))
                            .accessibility_label(format!("Account menu for {name}"))
                            .label("Signed in as")
                            .item(
                                PopupMenuItem::new(name.clone())
                                    .icon(I::UserRound)
                                    .disabled(true),
                            )
                            .separator()
                            .item(
                                PopupMenuItem::new("Edit display name")
                                    .disabled(busy)
                                    .on_click(move |_, w, cx| {
                                        let _ = edit.update(cx, |s, cx| s.open_name_dialog(w, cx));
                                    }),
                            )
                            .item(
                                PopupMenuItem::new("Sign out")
                                    .icon(I::LogOut)
                                    .danger()
                                    .disabled(busy)
                                    .on_click(move |_, _, cx| {
                                        let _ = entity.update(cx, |s, cx| {
                                            if !s.busy {
                                                s.session(None, cx);
                                                cx.notify();
                                            }
                                        });
                                    }),
                            )
                    }),
            );
        } else {
            if self.oidc {
                let signin = Button::new("sign-in")
                    .label("Sign in")
                    .h(px(32.))
                    .px_3()
                    .on_click(cx.listener(|s, _, _, cx| {
                        if !s.busy {
                            s.login();
                            cx.notify();
                        }
                    }));
                controls = controls.child(if primary_signin {
                    signin.primary()
                } else {
                    signin
                        .ghost()
                        .bg(rgb(t.control))
                        .border_1()
                        .border_color(rgb(t.line))
                });
            }
            if self.developer {
                controls = controls.child(
                    Button::new("dev-sign-in")
                        .label("Dev sign in")
                        .h(px(32.))
                        .ghost()
                        .bg(rgb(t.control))
                        .border_1()
                        .border_color(rgb(t.line))
                        .on_click(cx.listener(|s, _, _, cx| {
                            if !s.busy {
                                s.ask("Development user ID", "", |s, id, cx| {
                                    s.session(Some(id), cx)
                                });
                                cx.notify();
                            }
                        })),
                );
            }
        }
        controls
    }
    pub(super) fn command(&mut self, key: &str, cx: &mut Context<Self>) {
        if self.busy || self.user.is_none() {
            return;
        }
        self.flush_inspector_drafts(cx);
        match key {
            "1" => self.editor.set_mode(Some(Kind::Node)),
            "2" => self.editor.set_mode(Some(Kind::Line)),
            "3" => self.editor.set_mode(Some(Kind::Area)),
            "escape" => self.editor.set_mode(None),
            "enter" => self.editor.finish(),
            "delete" | "backspace" => {
                if let Some(id) = self.editor.selected {
                    self.editor.edit(|g| g.delete(id))
                }
            }
            "undo" => self.editor.undo(),
            "redo" => self.editor.redo(),
            _ => return,
        }
        self.changed(cx)
    }
    fn floating_editor_dock(
        &self,
        tight: bool,
        show_draw_actions: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let can_undo = !self.busy && self.editor.can_undo();
        let can_redo = !self.busy && self.editor.can_redo();
        let btn_size = if tight { 34. } else { 36. };

        let mut dock = floating_surface("editor-dock", t, self.light)
            .p_1()
            .rounded_xl()
            .flex()
            .items_center()
            .gap_1();

        for (key, title, icon, kind) in [
            ("escape", "Select (Esc)", I::MousePointer2, None),
            ("1", "Point (1)", I::MapPin, Some(Kind::Node)),
            ("2", "Line (2)", I::Route, Some(Kind::Line)),
            ("3", "Area (3)", I::Pentagon, Some(Kind::Area)),
        ] {
            let btn = Button::new(title)
                .icon(icon)
                .tooltip(title)
                .accessibility_label(title)
                .w(px(btn_size))
                .h(px(btn_size))
                .rounded_lg()
                .on_click(cx.listener(move |s, _, _, cx| s.command(key, cx)));
            dock = dock.child(if self.editor.mode == kind {
                btn.primary()
            } else {
                btn.ghost()
            });
        }

        dock = dock
            .child(div().w(px(1.)).h(px(20.)).mx_0p5().bg(rgb(t.line)))
            .child(
                Button::new("undo")
                    .icon(I::Undo2)
                    .w(px(btn_size))
                    .h(px(btn_size))
                    .rounded_lg()
                    .ghost()
                    .disabled(!can_undo)
                    .tooltip("Undo")
                    .accessibility_label("Undo")
                    .on_click(cx.listener(|s, _, _, cx| s.command("undo", cx))),
            )
            .child(
                Button::new("redo")
                    .icon(I::Redo2)
                    .w(px(btn_size))
                    .h(px(btn_size))
                    .rounded_lg()
                    .ghost()
                    .disabled(!can_redo)
                    .tooltip("Redo")
                    .accessibility_label("Redo")
                    .on_click(cx.listener(|s, _, _, cx| s.command("redo", cx))),
            );

        let mut stack = col().items_center().gap_2();
        if show_draw_actions && let Some(kind @ (Kind::Line | Kind::Area)) = self.editor.mode {
            let min_vertices = if kind == Kind::Line { 2 } else { 3 };
            let can_finish = self.editor.draft.len() >= min_vertices;
            let bar = floating_surface("floating-draw-actions", t, self.light)
                .p_1()
                .rounded_xl()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    Button::new("floating-finish-draw")
                        .icon(I::Check)
                        .label("Finish")
                        .h(px(30.))
                        .px_2p5()
                        .rounded_lg()
                        .primary()
                        .disabled(!can_finish || self.busy)
                        .on_click(cx.listener(|s, _, _, cx| s.command("enter", cx))),
                )
                .child(
                    Button::new("floating-cancel-draw")
                        .icon(I::X)
                        .label("Cancel")
                        .h(px(30.))
                        .px_2p5()
                        .rounded_lg()
                        .ghost()
                        .disabled(self.busy)
                        .on_click(cx.listener(|s, _, _, cx| s.command("escape", cx))),
                );
            stack = stack.child(bar);
        }
        stack.child(dock)
    }

    fn floating_map_controls(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme();
        let make_btn = |name: &'static str, delta: f64, icon: I, cx: &mut Context<Self>| {
            Button::new(name)
                .icon(icon)
                .accessibility_label(name)
                .tooltip(name)
                .w(px(34.))
                .h(px(34.))
                .rounded_lg()
                .ghost()
                .on_click(cx.listener(move |s, _, _, cx| {
                    if s.busy {
                        return;
                    }
                    if delta == 0. {
                        s.status.clear();
                        if s.offline || s.standalone {
                            return s.refresh(cx);
                        }
                        s.fetch_layer(true, cx);
                        s.viewport(cx)
                    } else {
                        s.map
                            .update(cx, |map, cx| map.zoom_at(map.camera.size * 0.5, delta, cx))
                    }
                }))
        };
        floating_surface("map-controls", t, self.light)
            .p_1()
            .rounded_xl()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .child(make_btn("Zoom in", 1., I::Plus, cx))
            .child(make_btn("Zoom out", -1., I::Minus, cx))
            .child(div().w(px(22.)).h(px(1.)).bg(rgb(t.line)))
            .child(make_btn("Reload", 0., I::RefreshCw, cx))
    }

    fn floating_telemetry(&self) -> Stateful<Div> {
        let t = self.theme();
        floating_surface("map-telemetry", t, self.light)
            .h(px(30.))
            .px_2p5()
            .rounded_lg()
            .flex()
            .items_center()
            .gap_2()
            .child(self.coords.clone())
            .child(div().w(px(1.)).h(px(12.)).flex_none().bg(rgb(t.line)))
            .child(label(t, format!("Zoom {:.2}", self.camera.zoom)).flex_none())
    }

    fn floating_status_banner(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme();
        let positive = self.status == "Changes published";
        let in_progress = self.status == "Publishing…";
        let (icon, icon_color) = if positive {
            (I::Check, t.accent)
        } else if in_progress {
            (I::Clock, t.muted)
        } else {
            (
                I::TriangleAlert,
                if self.light { 0x8a4f06 } else { 0xffcc70 },
            )
        };
        floating_surface("workspace-status", t, self.light)
            .max_w(px(460.))
            .pl_3()
            .pr_1p5()
            .py_1()
            .rounded_xl()
            .flex()
            .items_center()
            .gap_2()
            .child(div().text_xs().text_color(rgb(icon_color)).child(icon))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .text_color(rgb(t.text))
                    .truncate()
                    .child(self.status.clone()),
            )
            .child(
                Button::new("dismiss-workspace-status")
                    .icon(I::X)
                    .w(px(24.))
                    .h(px(24.))
                    .rounded_md()
                    .ghost()
                    .tooltip("Dismiss")
                    .accessibility_label("Dismiss message")
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.status.clear();
                        cx.notify();
                    })),
            )
    }

    fn render_history_sidebar(&self, sidebar_w: f32, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let count = self.history.len();
        let subtitle = match count {
            0 => "No changesets yet".to_owned(),
            1 => "1 changeset".to_owned(),
            n => format!("{n} changesets"),
        };

        let header = row()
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
                    .tooltip("Back to inspector")
                    .accessibility_label("Back to inspector")
                    .on_click(cx.listener(|s, _, w, cx| {
                        s.panel = Panel::Inspect;
                        s.focus.focus(w, cx);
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
                            .child("History"),
                    )
                    .child(label(t, subtitle).truncate()),
            )
            .child(
                Button::new("refresh-history")
                    .icon(I::RefreshCw)
                    .ghost()
                    .w(px(30.))
                    .h(px(30.))
                    .disabled(self.busy)
                    .tooltip("Refresh history")
                    .accessibility_label("Refresh history")
                    .on_click(cx.listener(|s, _, _, cx| {
                        if !s.busy {
                            s.changesets(cx);
                        }
                    })),
            );

        let mut body = col().gap_2p5().p_4();
        if self.history.is_empty() {
            body = body.child(
                col()
                    .items_center()
                    .gap_2p5()
                    .p_5()
                    .rounded_xl()
                    .bg(rgb(t.control))
                    .border_1()
                    .border_color(rgb(t.line))
                    .child(
                        div()
                            .w(px(36.))
                            .h(px(36.))
                            .rounded_lg()
                            .bg(rgb(t.panel))
                            .border_1()
                            .border_color(rgb(t.line))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(rgb(t.muted))
                            .child(I::Clock),
                    )
                    .child(
                        col()
                            .items_center()
                            .gap_0p5()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("No published changesets"),
                            )
                            .child(label(t, "Published edits for this world appear here.")),
                    ),
            );
        } else {
            for h in &self.history {
                let comment = h.comment.as_deref().unwrap_or_default().trim();
                let author = h.created_by.username.trim();
                let timestamp = h.created_at.format("%Y-%m-%d %H:%M").to_string();
                let mut item = col()
                    .gap_1p5()
                    .p_3()
                    .rounded_xl()
                    .bg(rgb(t.control))
                    .border_1()
                    .border_color(rgb(t.line))
                    .child(
                        row()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.accent))
                                    .child(format!("#{}", h.id)),
                            )
                            .child(label(t, timestamp)),
                    );
                if !comment.is_empty() {
                    item = item.child(
                        div()
                            .text_sm()
                            .text_color(rgb(t.text))
                            .child(comment.to_owned()),
                    );
                } else {
                    item = item.child(label(t, "No comment"));
                }
                if !author.is_empty() {
                    item = item.child(
                        row()
                            .gap_1p5()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(I::UserRound)
                            .child(author.to_owned()),
                    );
                }
                body = body.child(item);
            }
        }

        col()
            .gap_0()
            .w(px(sidebar_w))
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
            )
    }

    pub(super) fn tag(&mut self, id: Id, k: String, v: String, cx: &mut Context<Self>) {
        self.editor.edit(|g| {
            let tags = &mut g.0.get_mut(&id).unwrap().tags;
            if v.is_empty() {
                tags.remove(&k);
            } else {
                tags.insert(k, v);
            }
        });
        self.changed(cx)
    }
    fn workspace(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let compact = width < 720.;
        let narrow_header = width < 520.;
        let show_review_label = width >= 600.;
        let show_history_label = width >= 900.;
        let show_header_draft = width >= 860.;
        let editing = self.user.is_some();
        let visible = editing && self.show_sidebar.unwrap_or(!compact);
        let sidebar_w = self.sidebar_width(width, compact);
        let map_width = if visible && !compact {
            (width - sidebar_w - 5.).max(0.)
        } else {
            width
        };
        let compact_map = map_width < 640.;
        let tight_map = map_width < 430.;
        let dirty = self.editor.dirty();
        let change_count = if dirty {
            self.editor.changes().len()
        } else {
            0
        };
        let world_title = self
            .worlds
            .first()
            .map(|w| w.name.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.slug)
            .to_owned();
        let history_active = visible && self.panel == Panel::History;
        let review_active = visible && self.panel == Panel::Review;

        let brand = header_group()
            .child(
                Button::new("nav-home")
                    .ghost()
                    .h(px(36.))
                    .px_1p5()
                    .tooltip("Back to worlds")
                    .accessibility_label("Back to worlds")
                    .child(brand_mark(t, self.light, !narrow_header))
                    .on_click(cx.listener(|s, _, _, cx| {
                        if !s.busy {
                            s.back_to_worlds(cx)
                        }
                    })),
            )
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(rgb(t.muted))
                    .child(I::ChevronRight),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .max_w(px(220.))
                    .px_1()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(world_title),
            );

        let history_btn = {
            let mut btn = Button::new("history")
                .icon(I::Clock)
                .h(px(32.))
                .toggled(history_active)
                .tooltip("History")
                .accessibility_label("History")
                .on_click(cx.listener(move |s, _, _, cx| {
                    if s.busy {
                        return;
                    }
                    s.flush_inspector_drafts(cx);
                    if history_active {
                        s.panel = Panel::Inspect;
                    } else {
                        s.show_sidebar = Some(true);
                        s.changesets(cx);
                    }
                    cx.notify();
                }));
            if show_history_label {
                btn = btn.label("History");
            } else {
                btn = btn.w(px(32.));
            }
            if history_active {
                btn.ghost()
                    .bg(rgb(t.control))
                    .border_1()
                    .border_color(rgb(t.line))
            } else {
                btn.ghost()
            }
        };

        let review_btn = {
            let mut btn = Button::new("review")
                .icon(I::Check)
                .h(px(32.))
                .toggled(review_active)
                .tooltip("Review changes")
                .accessibility_label("Review changes")
                .on_click(cx.listener(move |s, _, w, cx| {
                    if s.busy {
                        return;
                    }
                    s.flush_inspector_drafts(cx);
                    if review_active {
                        s.panel = Panel::Inspect;
                        s.focus.focus(w, cx);
                    } else {
                        s.show_sidebar = Some(true);
                        s.panel = Panel::Review;
                    }
                    cx.notify();
                }));
            if show_review_label {
                btn = btn.label("Review");
            } else if change_count == 0 {
                btn = btn.w(px(32.));
            } else {
                btn = btn.px_2();
            }
            if change_count > 0 {
                btn = btn.primary().child(
                    div()
                        .min_w(px(18.))
                        .h(px(18.))
                        .px_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .bg(rgb(if self.light { 0x065644 } else { 0x0d3027 }))
                        .text_color(rgb(if self.light { 0xffffff } else { 0x6ee5ba }))
                        .child(change_count.to_string()),
                );
            } else if review_active {
                btn = btn
                    .ghost()
                    .bg(rgb(t.control))
                    .border_1()
                    .border_color(rgb(t.line));
            } else {
                btn = btn.ghost();
            }
            btn
        };

        let sidebar_btn = {
            let label = if visible {
                "Hide sidebar"
            } else {
                "Show sidebar"
            };
            let btn = Button::new("sidebar")
                .icon(I::PanelRight)
                .w(px(32.))
                .h(px(32.))
                .toggled(visible)
                .accessibility_label(label)
                .tooltip(label)
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.show_sidebar = Some(!visible);
                    cx.notify()
                }));
            if visible {
                btn.ghost().bg(rgb(t.control))
            } else {
                btn.ghost()
            }
        };

        let header_draft = if editing && show_header_draft {
            self.render_draft_status(cx)
        } else {
            None
        };
        let floating_draft_alert = if editing
            && !show_header_draft
            && !matches!(self.drafts.status, "" | "Saved locally" | "Saving…")
        {
            self.render_draft_status(cx)
        } else {
            None
        };

        let right_header = header_group()
            .when_some(header_draft, |d, status| {
                d.child(div().mr_1().child(status))
            })
            .when(editing, |d| {
                d.child(
                    header_group()
                        .child(history_btn)
                        .child(review_btn)
                        .child(sidebar_btn),
                )
                .child(header_divider(t))
            })
            .child(self.header_utilities(!dirty, narrow_header, cx));

        let header = app_header(t, brand, right_header);

        let telemetry = self.floating_telemetry();
        let telemetry_positioned = if editing && compact_map {
            telemetry.absolute().top_3().left_3()
        } else if compact {
            telemetry.absolute().bottom_3().left_3()
        } else {
            telemetry.absolute().bottom_4().left_4()
        };

        let map_controls = self.floating_map_controls(cx);
        let controls_positioned = if editing && tight_map {
            map_controls.absolute().bottom(px(62.)).right_3()
        } else if compact {
            map_controls.absolute().bottom_3().right_3()
        } else {
            map_controls.absolute().bottom_4().right_4()
        };

        let has_notifications = !self.status.is_empty() || floating_draft_alert.is_some();
        let map_stage = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .relative()
            .child(
                self.map_surface(
                    div()
                        .size_full()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|s, _, w, cx| s.focus.focus(w, cx)),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(|s, _, w, cx| s.focus.focus(w, cx)),
                        ),
                    cx,
                ),
            )
            .when(has_notifications, |d| {
                d.child(
                    div()
                        .absolute()
                        .top_3()
                        .left_3()
                        .right_3()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_2()
                        .when(!self.status.is_empty(), |stack| {
                            stack.child(self.floating_status_banner(cx))
                        })
                        .when_some(floating_draft_alert, |stack, alert| {
                            stack.child(
                                floating_surface("floating-draft-alert", t, self.light)
                                    .p_1()
                                    .rounded_full()
                                    .child(alert),
                            )
                        }),
                )
            })
            .child(telemetry_positioned)
            .when(editing, |d| {
                d.child(
                    div()
                        .absolute()
                        .left_3()
                        .right_3()
                        .when(compact, |w| w.bottom_3())
                        .when(!compact, |w| w.bottom_4())
                        .flex()
                        .justify_center()
                        .child(self.floating_editor_dock(tight_map, !visible, cx)),
                )
            })
            .child(controls_positioned);

        let main = div()
            .flex()
            .flex_1()
            .min_h_0()
            .relative()
            .child(map_stage)
            .when(visible, |d| {
                let sidebar = match self.panel {
                    Panel::Review => self.render_review_sidebar(width, compact, cx),
                    Panel::History => self.render_history_sidebar(sidebar_w, cx),
                    Panel::Inspect => col()
                        .w(px(sidebar_w))
                        .flex_none()
                        .bg(rgb(t.panel))
                        .p_4()
                        .child(
                            div()
                                .id("panel")
                                .overflow_y_scroll()
                                .flex_1()
                                .min_h_0()
                                .child(self.render_inspector(cx)),
                        ),
                };
                let splitter = div()
                    .w(px(5.))
                    .flex_none()
                    .cursor_col_resize()
                    .bg(rgb(t.panel))
                    .border_l_1()
                    .border_color(rgb(t.line))
                    .hover(move |d| d.bg(rgb(t.accent)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|s, _, _, _| s.resizing = true),
                    );

                if compact {
                    d.child(
                        sidebar
                            .absolute()
                            .right_0()
                            .top_0()
                            .bottom_0()
                            .border_l_1()
                            .border_color(rgb(t.line))
                            .shadow(floating_shadow(self.light))
                            .occlude(),
                    )
                } else {
                    d.child(splitter).child(sidebar)
                }
            });

        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .child(header)
            .child(main)
            .when(self.drafts.picker, |d| {
                d.child(self.draft_dialog(width, cx))
            })
    }
}
impl Render for Catlas {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme();
        if self.username_setup_pending && self.name_dialog.is_none() && !self.busy {
            self.open_name_dialog(window, cx);
        }
        let body = if let Some(input) = &self.input {
            let range = input.selection.clone();
            let focus = self.focus.clone();
            let entity = cx.entity();
            let text = div()
                .relative()
                .flex()
                .items_center()
                .rounded_md()
                .bg(rgb(t.control))
                .p_3()
                .overflow_hidden()
                .child(String::from_utf16_lossy(&input.text[..range.start]))
                .child(
                    div()
                        .bg(rgb(t.hover))
                        .child(String::from_utf16_lossy(&input.text[range.clone()])),
                )
                .child(div().w(px(2.)).h_5().bg(rgb(t.accent)))
                .child(String::from_utf16_lossy(&input.text[range.end..]))
                .child(
                    gpui::canvas(
                        |_, _, _| (),
                        move |bounds, _, w, cx| {
                            w.handle_input(
                                &focus,
                                gpui::ElementInputHandler::new(bounds, entity),
                                cx,
                            )
                        },
                    )
                    .absolute()
                    .inset_0(),
                );
            col()
                .size_full()
                .px_4()
                .items_center()
                .justify_center()
                .child(
                    col()
                        .w_full()
                        .max_w(px(420.))
                        .border_1()
                        .border_color(rgb(t.line))
                        .p_6()
                        .bg(rgb(t.panel))
                        .rounded_lg()
                        .gap_4()
                        .child(div().text_lg().child(input.title.clone()))
                        .child(text)
                        .child(
                            row()
                                .justify_end()
                                .child(button(cx, t, "Cancel", false, |s, _| s.input = None))
                                .child(button(cx, t, "Confirm", true, |s, cx| s.submit(cx))),
                        ),
                )
        } else if let Some(form) = &self.world_form {
            self.render_world_form(form, window.viewport_size().width.into(), cx)
        } else if self.slug.is_empty() {
            self.render_home(window.viewport_size().width.into(), cx)
        } else {
            if !self.drafts.picker {
                self.sync_inspector(window, cx);
                self.sync_review(window, cx);
                if let Some((inputs, comment)) = self.drafts.inputs.take() {
                    self.restore_inputs(inputs, window, cx);
                    self.review
                        .comment
                        .update(cx, |s, cx| s.set_value(comment, window, cx));
                }
            }
            self.workspace(window.viewport_size().width.into(), cx)
        };
        div()
            .size_full()
            .font_family("IBM Plex Sans")
            .text_sm()
            .text_color(rgb(t.text))
            .bg(rgb(t.bg))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                if s.name_dialog.is_some() {
                    if e.keystroke.key == "escape" {
                        s.submit_name(false, w, cx);
                    }
                    return;
                }
                if s.drafts.picker {
                    if e.keystroke.key == "escape" && s.drafts.confirm_discard.is_some() && !s.busy
                    {
                        s.drafts.confirm_discard = None;
                        cx.notify();
                    }
                    return;
                }
                if s.input.is_some() {
                    s.input_key(e, w, cx);
                    return;
                }
                if s.settings.open {
                    if e.keystroke.key == "escape" {
                        s.close_settings(w, cx);
                    }
                    return;
                }
                if w.has_focused_input(cx) {
                    if e.keystroke.key == "escape" {
                        s.focus.focus(w, cx);
                        cx.notify();
                    }
                    return;
                }
                if s.world_form.is_some() {
                    if e.keystroke.key == "escape" && !s.busy {
                        s.world_form = None;
                        s.status.clear();
                        cx.notify();
                    }
                    return;
                }
                if s.slug.is_empty() {
                    return;
                }
                let key = &e.keystroke.key;
                let m = e.keystroke.modifiers;
                if m.control || m.platform {
                    match key.as_str() {
                        "z" => s.command(if m.shift { "redo" } else { "undo" }, cx),
                        "y" => s.command("redo", cx),
                        _ => {}
                    }
                } else {
                    s.command(key, cx)
                }
            }))
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, w, cx| {
                if s.resizing {
                    s.sidebar = f32::from(w.viewport_size().width - e.position.x).clamp(208., 560.);
                    cx.notify()
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, _| s.resizing = false),
            )
            .relative()
            .child(body)
            .when(self.settings.open, |d| {
                d.child(self.render_settings_modal(window.viewport_size().width.into(), cx))
            })
            .when_some(self.name_dialog.as_ref(), |d, dialog| {
                d.child(self.render_name_dialog(dialog, cx))
            })
            .when_some(self.copy_notice.as_ref(), |d, (text, _)| {
                d.child(
                    div()
                        .absolute()
                        .top(px(64.))
                        .left_3()
                        .right_3()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .rounded_xl()
                                .px_3p5()
                                .py_2()
                                .bg(rgb(t.panel))
                                .border_1()
                                .border_color(rgb(t.line))
                                .shadow(floating_shadow(self.light))
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .child(*text),
                        ),
                )
            })
    }
}

// Cursor events should not rebuild panels or revalidate the graph.
impl Render for Coordinates {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .text_xs()
            .child(format!("X {:.1}    Z {:.1}", self.0.x, self.0.y))
    }
}

impl Catlas {
    pub(super) fn licenses_button(&self) -> Button {
        let url = if self.standalone {
            "./licenses.html"
        } else {
            "/licenses.html"
        };
        Button::new("licenses")
            .link()
            .h(px(36.))
            .px_3()
            .icon(I::ExternalLink)
            .label("Licenses")
            .accessibility_label("Licenses (opens in a new tab)")
            .tooltip("Open third-party licenses in a new tab")
            .on_click(move |_, _, _| {
                let _ = browser().open_with_url_and_target_and_features(url, "_blank", "noopener");
            })
    }
}
