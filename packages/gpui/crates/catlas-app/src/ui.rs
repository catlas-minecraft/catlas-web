use super::*;
use gpui::{Anchor, Div, KeyDownEvent, MouseButton, MouseMoveEvent, SharedString, div, px, rgb};

use gpui_kit::{
    assets::IconName as I,
    component::{
        Disableable as _, Theme as KitTheme, ThemeMode, WindowExt as _,
        button::{Button, ButtonVariants},
        menu::{DropdownMenu, PopupMenuItem},
    },
};
gpui_kit::assets::icon_assets!(
    pub(super) Icons,
    [
        Map,
        MapPin,
        MousePointer2,
        Pentagon,
        Route,
        Plus,
        Minus,
        RefreshCw,
        Undo2,
        Redo2,
        Layers,
        Clock,
        Sun,
        Moon,
        ArrowRight,
        ArrowLeft,
        ExternalLink,
        Compass,
        PanelRight,
        Check,
        Trash,
        Settings,
        SlidersHorizontal,
        Database,
        Info,
        Copy,
        Grid3x3,
        UserRoundCheck,
        UserRound,
        LogOut,
        Search,
        ChevronRight,
        ChevronDown,
        X,
        Tags,
        Sparkles,
        Building2,
        Cpu,
        Warehouse,
        Wheat,
        Trees,
        House,
        TrainFront,
        TrainFrontTunnel,
        TrainTrack,
        Pencil,
        TriangleAlert,
        Upload
    ]
);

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
    pub(super) fn auth(&self, primary_signin: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let theme_label = if self.light {
            "Switch to dark theme"
        } else {
            "Switch to light theme"
        };
        let mut controls = header_group().child(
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
    fn tools(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let mut bar = col()
            .w(px(64.))
            .flex_none()
            .p_2()
            .bg(rgb(t.panel))
            .border_r_1()
            .border_color(rgb(t.line));
        if self.user.is_some() {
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
                    .w_full()
                    .h(px(44.))
                    .on_click(cx.listener(move |s, _, _, cx| s.command(key, cx)));
                bar = bar.child(if self.editor.mode == kind {
                    btn.primary()
                } else {
                    btn.ghost()
                });
            }
        }
        bar = bar.child(div().flex_1());
        for (name, delta, icon) in [
            ("Zoom in", 1., I::Plus),
            ("Zoom out", -1., I::Minus),
            ("Reload", 0., I::RefreshCw),
        ] {
            bar = bar.child(
                Button::new(name)
                    .icon(icon)
                    .accessibility_label(name)
                    .tooltip(name)
                    .w_full()
                    .h(px(36.))
                    .ghost()
                    .bg(rgb(t.control))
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
                    })),
            );
        }
        let settings_btn = {
            let btn = Button::new("open-settings")
                .icon(I::Settings)
                .accessibility_label("Settings")
                .tooltip("Settings")
                .w_full()
                .h(px(36.))
                .toggled(self.settings.open)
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
        bar.child(div().h(px(1.)).mx_1().bg(rgb(t.line)))
            .child(settings_btn)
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
        let editing = self.user.is_some();
        let visible = editing && self.show_sidebar.unwrap_or(!compact);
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
        let can_undo = !self.busy && self.editor.can_undo();
        let can_redo = !self.busy && self.editor.can_redo();

        let brand = header_group()
            .child(
                Button::new("nav-home")
                    .ghost()
                    .h(px(32.))
                    .px_2()
                    .tooltip("Back to worlds")
                    .accessibility_label("Back to worlds")
                    .child(div().text_color(rgb(t.accent)).child(I::Map))
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child("Catlas"),
                    )
                    .on_click(cx.listener(|s, _, _, cx| {
                        if !s.busy {
                            s.back_to_worlds(cx)
                        }
                    })),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(t.muted))
                    .child(I::ChevronRight),
            )
            .child(
                div()
                    .max_w(px(180.))
                    .px_1p5()
                    .truncate()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(world_title),
            );

        let edit_actions = header_group()
            .child(
                Button::new("undo")
                    .icon(I::Undo2)
                    .w(px(32.))
                    .h(px(32.))
                    .ghost()
                    .disabled(!can_undo)
                    .tooltip("Undo")
                    .accessibility_label("Undo")
                    .on_click(cx.listener(|s, _, _, cx| s.command("undo", cx))),
            )
            .child(
                Button::new("redo")
                    .icon(I::Redo2)
                    .w(px(32.))
                    .h(px(32.))
                    .ghost()
                    .disabled(!can_redo)
                    .tooltip("Redo")
                    .accessibility_label("Redo")
                    .on_click(cx.listener(|s, _, _, cx| s.command("redo", cx))),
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
            if compact {
                btn = btn.w(px(32.));
            } else {
                btn = btn.label("History");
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
                .label("Review")
                .h(px(32.))
                .toggled(review_active)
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
                        .font_weight(gpui::FontWeight::SEMIBOLD)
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

        let header = div()
            .flex()
            .items_center()
            .flex_wrap()
            .flex_none()
            .gap_1p5()
            .px_3()
            .py_2p5()
            .min_h(px(52.))
            .bg(rgb(t.panel))
            .border_b_1()
            .border_color(rgb(t.line))
            .child(brand)
            .when(editing && !compact, |d| d.child(header_divider(t)))
            .when(editing, |d| d.child(edit_actions))
            .child(div().flex_1().min_w_2())
            .when(editing, |d| {
                d.child(
                    header_group()
                        .child(history_btn)
                        .child(review_btn)
                        .child(sidebar_btn),
                )
            })
            .when(editing && !compact, |d| d.child(header_divider(t)))
            .when(self.offline, |d| {
                d.child(div().text_sm().text_color(rgb(t.accent)).child("Offline"))
            })
            .when(!self.standalone && !self.offline, |d| {
                d.child(self.auth(!dirty, cx))
            });
        let main = div()
            .flex()
            .flex_1()
            .min_h_0()
            .child(self.tools(cx))
            .child(
                self.map_surface(
                    div()
                        .flex_1()
                        .min_w_0()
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
            .relative()
            .when(visible, |d| {
                let sidebar = if self.panel == Panel::Review {
                    self.render_review_sidebar(width, cx)
                } else {
                    let body = match self.panel {
                        Panel::Inspect => self.render_inspector(cx),
                        Panel::Review => unreachable!(),
                        Panel::History => {
                            let mut list = col().child("Changesets");
                            for h in &self.history {
                                let comment = h.comment.as_deref().unwrap_or_default().trim();
                                let mut item =
                                    col().gap_1().p_3().rounded_md().bg(rgb(t.control)).child(
                                        row()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(rgb(t.muted))
                                                    .child(format!("#{}", h.id)),
                                            )
                                            .child(label(t, h.created_at.to_rfc3339())),
                                    );
                                if !comment.is_empty() {
                                    item = item.child(
                                        div().text_color(rgb(t.text)).child(comment.to_owned()),
                                    );
                                }
                                list = list.child(item);
                            }
                            list
                        }
                    };
                    let mut sidebar = col()
                        .w(px(self.sidebar.min((width - 72.).max(0.))))
                        .flex_none()
                        .bg(rgb(t.panel))
                        .p_4();
                    if self.panel != Panel::Inspect {
                        sidebar =
                            sidebar.child(button(cx, t, "Back to inspector", false, |s, _| {
                                s.panel = Panel::Inspect
                            }))
                    }
                    sidebar.child(div().id("panel").overflow_y_scroll().flex_1().child(body))
                };
                let splitter = div()
                    .w(px(5.))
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
                    d.child(sidebar.absolute().right_0().top_0().bottom_0().occlude())
                } else {
                    d.child(splitter).child(sidebar)
                }
            });
        let footer = row()
            .flex_none()
            .h(px(35.))
            .px_3()
            .gap_2()
            .bg(rgb(t.panel))
            .border_t_1()
            .border_color(rgb(t.line))
            .child(self.coords.clone())
            .child(div().w(px(1.)).h(px(12.)).flex_none().bg(rgb(t.line)))
            .child(label(t, format!("Zoom {:.2}", self.camera.zoom)).flex_none())
            .child(
                row()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .when(!self.status.is_empty(), |d| {
                        d.child(div().w(px(1.)).h(px(12.)).flex_none().bg(rgb(t.line)))
                            .child(label(t, self.status.clone()).min_w_0().truncate())
                    }),
            )
            .when_some(self.render_draft_status(cx), |d, status| d.child(status));
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .child(header)
            .child(main)
            .child(footer)
            .when(self.settings.open, |d| {
                d.child(self.render_settings_modal(width, cx))
            })
            .when(self.drafts.picker, |d| {
                d.child(self.draft_dialog(width, cx))
            })
    }
}
impl Render for Catlas {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme();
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
            .when_some(self.copy_notice.as_ref(), |d, (text, _)| {
                d.child(
                    div()
                        .absolute()
                        .bottom(px(48.))
                        .left(px(24.))
                        .rounded_md()
                        .px_3()
                        .py_2()
                        .bg(rgb(t.panel))
                        .border_1()
                        .border_color(rgb(t.line))
                        .child(*text),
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
