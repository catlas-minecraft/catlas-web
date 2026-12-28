use super::*;
use catlas_ui::*;
use gpui::{
    Anchor, Div, FontWeight, KeyDownEvent, MouseButton, MouseMoveEvent, Stateful, div, px, rgb,
    rgba,
};

use catlas_ui::icons::IconName as I;
use gpui_kit::component::{
    Disableable as _, Theme as KitTheme, WindowExt as _,
    button::{Button, ButtonVariants},
    menu::{DropdownMenu, PopupMenuItem},
};
fn header_group() -> Div {
    div().flex().items_center().gap_1()
}
fn header_divider(t: &'static Theme) -> Div {
    div().w(px(1.)).h(px(18.)).mx_1().bg(rgb(t.line))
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
impl Catlas {
    pub(super) fn header_utilities(
        &self,
        primary_signin: bool,
        hide_theme: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let theme_label = if self.shared.light {
            "Switch to dark theme"
        } else {
            "Switch to light theme"
        };
        let mut controls = header_group();
        if self.shared.offline {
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
                    .icon(if self.shared.light { I::Moon } else { I::Sun })
                    .w(px(32.))
                    .h(px(32.))
                    .ghost()
                    .tooltip(theme_label)
                    .accessibility_label(theme_label)
                    .on_click(cx.listener(|s, _, _, cx| {
                        if !s.shared.busy {
                            s.set_theme(!s.shared.light, cx);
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
                    if !s.shared.busy {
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
        if self.shared.standalone || self.shared.offline {
            return controls;
        }
        if let Some(user) = &self.shared.user {
            let name = user.username.clone();
            let busy = self.shared.busy;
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
                                            if !s.shared.busy {
                                                s.session(None, cx);
                                                cx.notify();
                                            }
                                        });
                                    }),
                            )
                    }),
            );
        } else {
            if self.shared.oidc {
                let signin = Button::new("sign-in")
                    .label("Sign in")
                    .h(px(32.))
                    .px_3()
                    .on_click(cx.listener(|s, _, _, cx| {
                        if !s.shared.busy {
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
                            if !s.shared.busy {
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
        if self.shared.view_mode.is_bluemap() {
            if key == "escape" && self.shared.editor.selected.is_some() {
                self.shared.editor.selected = None;
                self.sync_bluemap_overlay(cx);
                cx.notify();
            }
            return;
        }
        if self.shared.panel == Panel::History {
            if key == "escape" {
                self.history_back(cx);
            }
            return;
        }
        if self.shared.busy || self.shared.user.is_none() {
            return;
        }
        self.flush_inspector_drafts(cx);
        match key {
            "1" => self.shared.editor.set_mode(Some(Kind::Node)),
            "2" => self.shared.editor.set_mode(Some(Kind::Line)),
            "3" => self.shared.editor.set_mode(Some(Kind::Area)),
            "escape" => self.shared.editor.set_mode(None),
            "enter" => self.shared.editor.finish(),
            "delete" | "backspace" => {
                if let Some(id) = self.shared.editor.selected {
                    self.shared.editor.edit(|g| g.delete(id))
                }
            }
            "undo" => self.shared.editor.undo(),
            "redo" => self.shared.editor.redo(),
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
        let can_undo = !self.shared.busy && self.shared.editor.can_undo();
        let can_redo = !self.shared.busy && self.shared.editor.can_redo();
        let btn_size = if tight { 34. } else { 36. };

        let mut dock = floating_surface("editor-dock", t, self.shared.light)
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
            dock = dock.child(if self.shared.editor.mode == kind {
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
        if show_draw_actions && let Some(kind @ (Kind::Line | Kind::Area)) = self.shared.editor.mode
        {
            let min_vertices = if kind == Kind::Line { 2 } else { 3 };
            let can_finish = self.shared.editor.draft.len() >= min_vertices;
            let bar = floating_surface("floating-draw-actions", t, self.shared.light)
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
                        .disabled(!can_finish || self.shared.busy)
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
                        .disabled(self.shared.busy)
                        .on_click(cx.listener(|s, _, _, cx| s.command("escape", cx))),
                );
            stack = stack.child(bar);
        }
        stack.child(dock)
    }

    fn floating_view_switcher(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme();
        let mut switcher = floating_surface("view-mode-switcher", t, self.shared.light)
            .p_1()
            .rounded_xl()
            .flex()
            .items_center()
            .gap_1();
        for (id, mode, icon, label, description) in [
            (
                "view-mode-2d",
                ViewMode::Tiles2D,
                I::Layers,
                "2D",
                "2D tiles",
            ),
            (
                "view-mode-3d",
                ViewMode::BlueMap(BlueMapProjection::Perspective),
                I::Box,
                "3D",
                "BlueMap perspective (read-only)",
            ),
            (
                "view-mode-ortho",
                ViewMode::BlueMap(BlueMapProjection::Orthographic),
                I::Grid3x3,
                "3D Flat",
                "BlueMap 3D Flat (top-down, read-only)",
            ),
        ] {
            let active = self.shared.view_mode == mode;
            let button = Button::new(id)
                .icon(icon)
                .label(label)
                .h(px(30.))
                .px_2p5()
                .rounded_lg()
                .toggled(active)
                .tooltip(description)
                .accessibility_label(description)
                .on_click(cx.listener(move |s, _, _, cx| {
                    if !s.shared.busy {
                        s.set_view_mode(mode, cx);
                    }
                }));
            switcher = switcher.child(if active {
                button.primary()
            } else {
                button.ghost()
            });
        }
        switcher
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
                    if s.shared.busy {
                        return;
                    }
                    if s.shared.view_mode.is_bluemap() {
                        if delta == 0. {
                            s.shared.status.clear();
                            s.shared.bluemap.update(cx, |v, cx| v.reload(cx));
                            s.viewport(cx);
                        } else {
                            let factor = if delta > 0. { 0.72 } else { 1.38 };
                            s.shared.bluemap.update(cx, |v, cx| v.zoom_by(factor, cx));
                        }
                    } else if delta == 0. {
                        s.shared.status.clear();
                        if s.shared.offline || s.shared.standalone {
                            return s.refresh(cx);
                        }
                        s.fetch_layer(true, cx);
                        s.viewport(cx)
                    } else {
                        s.shared
                            .map
                            .update(cx, |map, cx| map.zoom_at(map.camera.size * 0.5, delta, cx))
                    }
                }))
        };
        let mut box_div = floating_surface("map-controls", t, self.shared.light)
            .p_1()
            .rounded_xl()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .child(make_btn("Zoom in", 1., I::Plus, cx))
            .child(make_btn("Zoom out", -1., I::Minus, cx))
            .child(div().w(px(22.)).h(px(1.)).bg(rgb(t.line)));
        if self.shared.view_mode == ViewMode::BlueMap(BlueMapProjection::Perspective) {
            box_div = box_div.child(
                Button::new("reset-north")
                    .icon(I::Compass)
                    .accessibility_label("Reset camera orientation")
                    .tooltip("Reset north & tilt")
                    .w(px(34.))
                    .h(px(34.))
                    .rounded_lg()
                    .ghost()
                    .on_click(cx.listener(|s, _, _, cx| {
                        if !s.shared.busy {
                            s.shared.bluemap.update(cx, |v, cx| v.reset_orientation(cx));
                        }
                    })),
            );
        }
        box_div.child(make_btn("Reload", 0., I::RefreshCw, cx))
    }

    fn floating_telemetry(&self, cx: &Context<Self>) -> Stateful<Div> {
        let t = self.theme();
        let metric = if self.shared.view_mode.is_bluemap() {
            format!("Dist {:.0}", self.shared.bluemap.read(cx).camera().distance)
        } else {
            format!("Zoom {:.2}", self.shared.camera.zoom)
        };
        floating_surface("map-telemetry", t, self.shared.light)
            .h(px(30.))
            .px_2p5()
            .rounded_lg()
            .flex()
            .items_center()
            .gap_2()
            .child(self.coords.clone())
            .child(div().w(px(1.)).h(px(12.)).flex_none().bg(rgb(t.line)))
            .child(label(t, metric).flex_none())
    }

    fn floating_status_banner(&self, message: &str, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme();
        let positive = message == "Changes published";
        let in_progress = message == "Publishing…" || message == "Loading BlueMap…";
        let (icon, icon_color) = if positive {
            (I::Check, t.accent)
        } else if in_progress {
            (I::Clock, t.muted)
        } else {
            (
                I::TriangleAlert,
                if self.shared.light {
                    0x8a4f06
                } else {
                    0xffcc70
                },
            )
        };
        floating_surface("workspace-status", t, self.shared.light)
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
                    .child(message.to_owned()),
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
                        s.shared.status.clear();
                        s.bluemap_status = None;
                        cx.notify();
                    })),
            )
    }

    pub(super) fn tag(&mut self, id: Id, k: String, v: String, cx: &mut Context<Self>) {
        self.shared.editor.edit(|g| {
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
        let compact = width < COMPACT_WIDTH;
        let narrow_header = width < 520.;
        let show_review_label = width >= 600.;
        let show_history_label = width >= 900.;
        let show_header_draft = width >= 860.;
        let editing = self.shared.user.is_some();
        let in_3d = self.shared.view_mode.is_bluemap();
        let has_bluemap = self.resolved_bluemap().is_some();
        let browsing = self.shared.panel == Panel::History;
        let visible = browsing
            || (in_3d
                && self.shared.editor.selected.is_some()
                && self.show_sidebar.unwrap_or(true))
            || (editing && self.show_sidebar.unwrap_or(!compact));
        let sidebar_w = self.sidebar_width(width, compact);
        let map_width = if visible {
            width - self.desktop_sidebar_space(width)
        } else {
            width
        };
        let compact_map = map_width < 640.;
        let tight_map = map_width < 430.;
        let dirty = self.shared.editor.dirty();
        let change_count = if dirty {
            self.shared.editor.changes().len()
        } else {
            0
        };
        let world_title = self
            .shared
            .worlds
            .first()
            .map(|w| w.name.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.shared.slug)
            .to_owned();
        let history_active = visible && self.shared.panel == Panel::History;
        let review_active = visible && self.shared.panel == Panel::Review;

        let brand = header_group()
            .child(
                Button::new("nav-home")
                    .ghost()
                    .h(px(36.))
                    .px_1p5()
                    .tooltip("Back to worlds")
                    .accessibility_label("Back to worlds")
                    .child(brand_mark(t, self.shared.light, !narrow_header))
                    .on_click(cx.listener(|s, _, _, cx| {
                        if !s.shared.busy {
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
                    if s.shared.busy {
                        return;
                    }
                    s.flush_inspector_drafts(cx);
                    if history_active {
                        s.leave_history(cx);
                    } else {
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
                    if s.shared.busy {
                        return;
                    }
                    s.flush_inspector_drafts(cx);
                    if review_active {
                        s.shared.panel = Panel::Inspect;
                        s.shared.focus.focus(w, cx);
                    } else {
                        s.show_sidebar = Some(true);
                        if history_active {
                            s.leave_history(cx);
                        }
                        s.shared.panel = Panel::Review;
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
                        .bg(rgb(if self.shared.light {
                            0x065644
                        } else {
                            0x0d3027
                        }))
                        .text_color(rgb(if self.shared.light {
                            0xffffff
                        } else {
                            0x6ee5ba
                        }))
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
                    if history_active {
                        s.leave_history(cx);
                    }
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
            .when(!self.shared.standalone && !self.shared.offline, |d| {
                d.child(history_btn)
            })
            .when(editing, |d| {
                d.child(review_btn)
                    .child(sidebar_btn)
                    .child(header_divider(t))
            })
            .child(self.header_utilities(!dirty, narrow_header, cx));

        let header = app_header(t, brand, right_header);

        let telemetry = self.floating_telemetry(cx);
        let telemetry_positioned = if editing && !in_3d && compact_map {
            telemetry.absolute().top_3().left_3()
        } else if compact {
            telemetry.absolute().bottom_3().left_3()
        } else {
            telemetry.absolute().bottom_4().left_4()
        };

        let map_controls = self.floating_map_controls(cx);
        let controls_positioned = if editing && !in_3d && tight_map {
            map_controls.absolute().bottom(px(62.)).right_3()
        } else if compact {
            map_controls.absolute().bottom_3().right_3()
        } else {
            map_controls.absolute().bottom_4().right_4()
        };

        let banner_message: Option<String> = if !self.shared.status.is_empty() {
            Some(self.shared.status.clone())
        } else if in_3d {
            self.bluemap_status.clone()
        } else {
            None
        };
        let has_notifications = banner_message.is_some() || floating_draft_alert.is_some();
        // Keep both camera viewports fixed under the sidebar. Only the
        // floating controls follow the unobstructed part of the map.
        let surface_wrapper = div()
            .absolute()
            .left_0()
            .top_0()
            .w(px(width))
            .h_full()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| s.shared.focus.focus(w, cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|s, _, w, cx| s.shared.focus.focus(w, cx)),
            );
        let map_stage = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .relative()
            .child(if in_3d {
                surface_wrapper
                    .child(self.shared.bluemap.clone())
                    .children(self.bluemap_menu.as_ref().map(|m| m.render()))
                    .into_any_element()
            } else {
                self.map_surface(surface_wrapper, cx).into_any_element()
            })
            .when(has_bluemap, |d| {
                d.child(self.floating_view_switcher(cx).absolute().top_3().right_3())
            })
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
                        .when_some(banner_message, |stack, msg| {
                            stack.child(self.floating_status_banner(&msg, cx))
                        })
                        .when_some(floating_draft_alert, |stack, alert| {
                            stack.child(
                                floating_surface("floating-draft-alert", t, self.shared.light)
                                    .p_1()
                                    .rounded_full()
                                    .child(alert),
                            )
                        }),
                )
            })
            .child(telemetry_positioned)
            .when(editing && !browsing && !in_3d, |d| {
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
            .when(compact && browsing, |d| d.flex_col())
            .child(map_stage)
            .when(visible, |d| {
                let sidebar = match self.shared.panel {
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
                    .w(px(SPLITTER_WIDTH))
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

                if compact && browsing {
                    d.child(
                        sidebar
                            .w_full()
                            .h(gpui::relative(0.48))
                            .border_t_1()
                            .border_color(rgb(t.line)),
                    )
                } else if compact {
                    d.child(
                        sidebar
                            .absolute()
                            .right_0()
                            .top_0()
                            .bottom_0()
                            .border_l_1()
                            .border_color(rgb(t.line))
                            .shadow(floating_shadow(self.shared.light))
                            .occlude(),
                    )
                } else {
                    d.child(splitter.occlude()).child(sidebar.occlude())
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
        if self.username_setup_pending && self.name_dialog.is_none() && !self.shared.busy {
            self.open_name_dialog(window, cx);
        }
        let body = if let Some(input) = &self.input {
            let range = input.selection.clone();
            let focus = self.shared.focus.clone();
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
        } else if let Some(form) = &self.home.form {
            self.render_world_form(form, window.viewport_size().width.into(), cx)
        } else if self.shared.slug.is_empty() {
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
        let in_3d_stage = !self.shared.slug.is_empty()
            && self.shared.view_mode.is_bluemap()
            && self.input.is_none()
            && self.home.form.is_none()
            && !self.drafts.picker;
        if self.shared.window_transparent != in_3d_stage {
            self.shared.window_transparent = in_3d_stage;
            window.set_background_appearance(if in_3d_stage {
                WindowBackgroundAppearance::Transparent
            } else {
                WindowBackgroundAppearance::Opaque
            });
            let bg: gpui::Hsla = if in_3d_stage {
                gpui::transparent_black()
            } else {
                rgb(t.panel).into()
            };
            KitTheme::update(cx, |kit| {
                kit.colors.background = bg;
            });
        }
        if self.shared.bluemap.read(cx).is_visible() != in_3d_stage {
            self.shared
                .bluemap
                .update(cx, |v, cx| v.set_visible(in_3d_stage, cx));
        }

        div()
            .size_full()
            .font_family("IBM Plex Sans")
            .text_sm()
            .text_color(rgb(t.text))
            .when(!in_3d_stage, |d| d.bg(rgb(t.bg)))
            .track_focus(&self.shared.focus)
            .on_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                if s.name_dialog.is_some() {
                    if e.keystroke.key == "escape" {
                        s.submit_name(false, w, cx);
                    }
                    return;
                }
                if s.drafts.picker {
                    if e.keystroke.key == "escape"
                        && s.drafts.confirm_discard.is_some()
                        && !s.shared.busy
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
                        s.shared.focus.focus(w, cx);
                        cx.notify();
                    }
                    return;
                }
                if s.home.form.is_some() {
                    if e.keystroke.key == "escape" && !s.shared.busy {
                        s.home.form = None;
                        s.shared.status.clear();
                        cx.notify();
                    }
                    return;
                }
                if s.shared.slug.is_empty() {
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
                    s.shared.sidebar =
                        f32::from(w.viewport_size().width - e.position.x).clamp(208., 560.);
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
                                .shadow(floating_shadow(self.shared.light))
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
        let text = match self.y {
            Some(y) => format!("X {:.1}  Y {:.1}  Z {:.1}", self.pos.x, y, self.pos.y),
            None => format!("X {:.1}    Z {:.1}", self.pos.x, self.pos.y),
        };
        div().text_xs().child(text)
    }
}
