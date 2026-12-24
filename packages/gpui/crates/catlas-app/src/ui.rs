use super::*;
use catlas_core::Entity as FeatureEntity;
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
        Compass,
        PanelRight,
        Check,
        Trash,
        Settings,
        SlidersHorizontal,
        Database,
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
        TrainTrack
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
use gpui_kit::component::input::{Input, InputState};
pub(super) struct WorldForm {
    name: gpui::Entity<InputState>,
    slug: gpui::Entity<InputState>,
    tiles: gpui::Entity<InputState>,
}
impl WorldForm {
    fn render(&self, app: &Catlas, cx: &mut Context<Catlas>) -> gpui::Stateful<Div> {
        let t = app.theme();
        let field = |title: &'static str, state: &gpui::Entity<InputState>, hint: &'static str| {
            col()
                .gap_2()
                .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(title))
                .child(Input::new(state).disabled(app.busy))
                .child(label(t, hint))
        };
        div()
            .id("create-world")
            .size_full()
            .overflow_y_scroll()
            .child(
                div().flex().justify_center().p_4().child(
                    col()
                        .w_full()
                        .max_w(px(580.))
                        .gap_5()
                        .p_6()
                        .rounded_xl()
                        .bg(rgb(t.panel))
                        .child(label(t, "CATLAS   /   WORLDS"))
                        .child(
                            div()
                                .text_2xl()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child("Create world"),
                        )
                        .child(field("World name", &self.name, "Up to 128 characters."))
                        .child(field(
                            "World slug",
                            &self.slug,
                            "Lowercase letters, numbers and hyphens. Leave blank to use the name.",
                        ))
                        .child(field(
                            "Config URL",
                            &self.tiles,
                            "Required URL or path to world.json.",
                        ))
                        .when(!app.status.is_empty(), |d| {
                            d.child(
                                div()
                                    .text_color(rgb(if app.light { 0xad2537 } else { 0xff968b }))
                                    .child(app.status.clone()),
                            )
                        })
                        .child(
                            row()
                                .flex_wrap()
                                .justify_end()
                                .child(button(cx, t, "Cancel", false, |s, _| {
                                    s.world_form = None;
                                    s.status.clear()
                                }))
                                .child(
                                    button(
                                        cx,
                                        t,
                                        if app.busy {
                                            "Creating…"
                                        } else {
                                            "Create world"
                                        },
                                        true,
                                        |s, cx| {
                                            let Some(f) = &s.world_form else { return };
                                            let value = |field: &gpui::Entity<InputState>| {
                                                field.read(cx).value().trim().to_owned()
                                            };
                                            let name = value(&f.name);
                                            let mut slug = value(&f.slug);
                                            if slug.is_empty() {
                                                slug = name
                                                    .to_lowercase()
                                                    .split_whitespace()
                                                    .collect::<Vec<_>>()
                                                    .join("-");
                                            }
                                            s.create(name, slug, value(&f.tiles), cx);
                                        },
                                    )
                                    .icon(I::Plus),
                                ),
                        ),
                ),
            )
    }
}
impl Catlas {
    pub(super) fn theme(&self) -> &'static Theme {
        if self.light { &LIGHT } else { &DARK }
    }
    fn auth(&self, primary_signin: bool, cx: &mut Context<Self>) -> Div {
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
        if let Some(name) = &self.user {
            let name = name.clone();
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
    fn home(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let mut cards = col().w_full().max_w(px(800.)).gap_3().pt_8().pb_8().child(
            row()
                .flex_wrap()
                .justify_between()
                .mb_3()
                .child(
                    col().gap_1().child(label(t, "WORKSPACE")).child(
                        div()
                            .text_3xl()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child("Worlds"),
                    ),
                )
                .child(
                    Button::new("new-world")
                        .primary()
                        .icon(I::Plus)
                        .label("Create world")
                        .h(px(36.))
                        .on_click(cx.listener(|s, _, w, cx| {
                            if s.user.is_none() {
                                s.status = "Sign in to create a world.".into();
                            } else {
                                s.status.clear();
                                let mut field =
                                    |hint| cx.new(|cx| InputState::new(w, cx).placeholder(hint));
                                let form = WorldForm {
                                    name: field("My world"),
                                    slug: field("my-world"),
                                    tiles: field("/tiles/my-world/world.json"),
                                };
                                form.name.update(cx, |input, cx| input.focus(w, cx));
                                s.world_form = Some(form);
                            }
                            cx.notify()
                        })),
                ),
        );
        for w in &self.worlds {
            let slug = w["slug"].as_str().unwrap_or_default().to_owned();
            let name = w["name"].as_str().unwrap_or(&slug).to_owned();
            cards = cards.child(
                row()
                    .p_4()
                    .gap_4()
                    .bg(rgb(t.panel))
                    .border_1()
                    .border_color(rgb(t.line))
                    .rounded_xl()
                    .child(
                        div()
                            .rounded_lg()
                            .p_3()
                            .bg(rgb(t.control))
                            .text_color(rgb(t.accent))
                            .text_xl()
                            .child(I::Map),
                    )
                    .child(
                        col()
                            .gap_1()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_lg()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(name),
                            )
                            .child(label(t, format!("/{slug}")).truncate()),
                    )
                    .child(
                        button(cx, t, format!("open-{slug}"), false, move |s, _| {
                            s.navigate(&format!("/worlds/{slug}"))
                        })
                        .label("Open")
                        .icon(I::ArrowRight),
                    ),
            );
        }
        if self.worlds.is_empty() {
            cards = cards.child(
                col()
                    .items_center()
                    .py_8()
                    .gap_4()
                    .rounded_xl()
                    .bg(rgb(t.panel))
                    .child(div().text_3xl().text_color(rgb(t.muted)).child(I::Map))
                    .child(if self.busy {
                        "Loading worlds…"
                    } else {
                        "No worlds loaded"
                    })
                    .when(!self.busy, |d| {
                        d.child(
                            button(cx, t, "Retry", false, |s, cx| s.refresh(cx)).icon(I::RefreshCw),
                        )
                    }),
            );
        }
        cards = cards.child(label(t, self.status.clone())).child(
            row()
                .flex_wrap()
                .justify_between()
                .mt_4()
                .p_5()
                .rounded_xl()
                .bg(rgb(t.control))
                .child(
                    col()
                        .gap_1()
                        .child(
                            div()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child("Sample map"),
                        )
                        .child(label(t, "Explore the map without signing in.")),
                )
                .child(
                    button(cx, t, "Explore", false, |s, _| s.navigate("/sample"))
                        .icon(I::Compass)
                        .outline(),
                ),
        );
        col()
            .size_full()
            .gap_0()
            .child(
                row()
                    .px_6()
                    .py_2p5()
                    .min_h(px(52.))
                    .flex_wrap()
                    .bg(rgb(t.panel))
                    .border_b_1()
                    .border_color(rgb(t.line))
                    .justify_between()
                    .child(
                        row()
                            .child(div().text_color(rgb(t.accent)).child(I::Map))
                            .text_base()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child("Catlas"),
                    )
                    .child(self.auth(true, cx)),
            )
            .child(
                div()
                    .id("worlds")
                    .flex_1()
                    .overflow_y_scroll()
                    .flex()
                    .justify_center()
                    .px_6()
                    .child(cards),
            )
    }
    pub(super) fn command(&mut self, key: &str, cx: &mut Context<Self>) {
        if self.busy {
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
                .on_click(cx.listener(|s, _, _, cx| {
                    if !s.busy {
                        s.toggle_settings(cx);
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
    fn review(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let mut panel = col().child(
            div()
                .text_lg()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child("Review changes"),
        );
        let errors = self.editor.graph().validate();
        if errors.is_empty() && self.editor.dirty() {
            if self.user.is_some() {
                panel = panel.child(button(cx, t, "Publish", true, |s, _| {
                    s.ask("Changeset comment", "", |s, c, cx| s.save(c, cx));
                }))
            } else {
                panel = panel.child(label(t, "Sign in to publish."))
            }
        }
        for (id, reason) in errors {
            panel = panel.child(
                div()
                    .text_color(rgb(0xe97d55))
                    .child(format!("{id:?} {reason}")),
            )
        }
        for c in self.editor.changes() {
            let info = |e: &FeatureEntity| {
                if e.geometry_kind == Kind::Node {
                    format!("({}, {}, {}) {:?}", e.geom.x, e.geom.y, e.geom.z, e.tags)
                } else {
                    format!("{:?} {:?}", e.node_refs, e.tags)
                }
            };
            let mut card = col()
                .p_3()
                .rounded_md()
                .bg(rgb(t.control))
                .child(format!("{} {:?}", c.action, c.id));
            if let Some(e) = c.before {
                card = card.child(label(t, format!("− {}", info(e))))
            }
            if let Some(e) = c.after {
                card = card.child(label(t, format!("+ {}", info(e))))
            }
            panel = panel.child(card)
        }
        panel
    }
    fn workspace(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let compact = width < 720.;
        let visible = self.show_sidebar.unwrap_or(!compact);
        let dirty = self.editor.dirty();
        let change_count = if dirty {
            self.editor.changes().len()
        } else {
            0
        };
        let world_title = self
            .worlds
            .first()
            .and_then(|w| w["name"].as_str())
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
                    .on_click(cx.listener(|s, _, _, _| {
                        if !s.busy {
                            s.navigate("/")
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

        let tile_toggle = {
            let mut btn = Button::new("catlast-tiles")
                .icon(I::Layers)
                .h(px(32.))
                .toggled(self.catlast)
                .tooltip("Toggle Catlast tiles")
                .accessibility_label("Toggle Catlast tiles")
                .on_click(cx.listener(|s, _, _, cx| {
                    if !s.busy {
                        s.toggle_catlast(cx);
                        cx.notify();
                    }
                }));
            if compact {
                btn = btn.w(px(32.));
            } else {
                btn = btn.label("Catlast tiles");
            }
            if self.catlast {
                btn.primary().outline()
            } else {
                btn.ghost()
            }
        };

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
                .on_click(cx.listener(move |s, _, _, cx| {
                    if s.busy {
                        return;
                    }
                    s.flush_inspector_drafts(cx);
                    if review_active {
                        s.panel = Panel::Inspect;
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
            .when(!compact, |d| d.child(header_divider(t)))
            .child(edit_actions)
            .when(!compact, |d| d.child(header_divider(t)))
            .child(tile_toggle)
            .child(div().flex_1().min_w_2())
            .child(
                header_group()
                    .child(history_btn)
                    .child(review_btn)
                    .child(sidebar_btn),
            )
            .when(!compact, |d| d.child(header_divider(t)))
            .child(self.auth(!dirty, cx));
        let body = match self.panel {
            Panel::Inspect => self.render_inspector(cx),
            Panel::Review => self.review(cx),
            Panel::History => {
                let mut list = col().child("Changesets");
                for h in &self.history {
                    list = list.child(
                        col()
                            .p_3()
                            .rounded_md()
                            .bg(rgb(t.control))
                            .child(format!(
                                "#{}  {}",
                                h["id"],
                                h["comment"].as_str().unwrap_or_default()
                            ))
                            .child(label(
                                t,
                                h["createdAt"].as_str().unwrap_or_default().to_owned(),
                            )),
                    )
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
            sidebar = sidebar.child(button(cx, t, "Back to inspector", false, |s, _| {
                s.panel = Panel::Inspect
            }))
        }
        sidebar = sidebar.child(div().id("panel").overflow_y_scroll().flex_1().child(body));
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
        let main = div()
            .flex()
            .flex_1()
            .min_h_0()
            .child(self.tools(cx))
            .child(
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
                    )
                    .child(self.map.clone()),
            )
            .relative()
            .when(visible, |d| {
                if compact {
                    d.child(sidebar.absolute().right_0().top_0().bottom_0().occlude())
                } else {
                    d.child(splitter).child(sidebar)
                }
            });
        let footer = row()
            .flex_none()
            .px_3()
            .py_2()
            .bg(rgb(t.panel))
            .child(self.coords.clone())
            .child(label(t, format!("Zoom {:.2}", self.camera.zoom)))
            .child(label(t, self.status.clone()).truncate());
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
            div().size_full().child(form.render(self, cx))
        } else if self.sample {
            div().size_full().child(self.map.clone())
        } else if self.slug.is_empty() {
            self.home(cx)
        } else {
            self.sync_inspector(window, cx);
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
                if s.input.is_some() {
                    s.input_key(e, w, cx);
                    return;
                }
                if s.settings.open {
                    if e.keystroke.key == "escape" {
                        s.close_settings(cx);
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
                if s.slug.is_empty() || s.sample {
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
            .child(body)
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
