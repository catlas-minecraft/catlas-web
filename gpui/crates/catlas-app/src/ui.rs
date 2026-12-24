use super::*;
use catlas_core::Entity as FeatureEntity;
use gpui::{Anchor, Div, KeyDownEvent, MouseButton, MouseMoveEvent, SharedString, div, px, rgb};

use gpui_kit::{
    assets::IconName as I,
    component::{
        Theme as KitTheme, ThemeMode,
        button::{Button, ButtonVariants},
        menu::{DropdownMenu, PopupMenuItem},
    },
};
gpui_kit::assets::icon_assets!(pub(super) Icons, [Map, MapPin, MousePointer2, Pentagon, Route, Plus, Minus, RefreshCw, Undo2, Redo2, Layers, Clock, Sun, Moon, ArrowRight, Compass, PanelRight, Check, Trash, UserRoundCheck, UserRound, LogOut]);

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
        kit.colors.button_primary = rgb(t.accent).into();
        kit.colors.button_primary_foreground = rgb(if light { 0xffffff } else { 0x0d3027 }).into();
        kit.colors.button_primary_hover = rgb(if light { 0x086853 } else { 0x95f1cf }).into();
        kit.colors.button_primary_active = rgb(if light { 0x065644 } else { 0x50cfa5 }).into();
        kit.colors.popover = rgb(t.panel).into();
        kit.colors.popover_foreground = rgb(t.text).into();
        kit.colors.border = rgb(t.line).into();
        kit.colors.muted_foreground = rgb(t.muted).into();
    });
}

struct Theme {
    bg: u32,
    panel: u32,
    text: u32,
    muted: u32,
    control: u32,
    hover: u32,
    line: u32,
    accent: u32,
}
const DARK: Theme = Theme {
    bg: 0x101317,
    panel: 0x191e24,
    text: 0xe7eff7,
    muted: 0xa3b4c7,
    control: 0x252c34,
    hover: 0x364351,
    line: 0x303940,
    accent: 0x6ee5ba,
};
const LIGHT: Theme = Theme {
    bg: 0xe9eff2,
    panel: 0xffffff,
    text: 0x162932,
    muted: 0x4f6670,
    control: 0xecf2f4,
    hover: 0xdce6eb,
    line: 0xd5e1e5,
    accent: 0x087761,
};

fn row() -> Div {
    div().flex().items_center().gap_2()
}
fn col() -> Div {
    div().flex().flex_col().gap_2()
}
fn label(t: &'static Theme, text: impl Into<SharedString>) -> Div {
    div().text_xs().text_color(rgb(t.muted)).child(text.into())
}
fn button(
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
    fn theme(&self) -> &'static Theme {
        if self.light { &LIGHT } else { &DARK }
    }
    fn auth(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let mut controls = row().child(
            button(
                cx,
                t,
                if self.light { "Dark" } else { "Light" },
                false,
                |s, cx| {
                    s.light = !s.light;
                    apply_theme(s.light, cx)
                },
            )
            .icon(if self.light { I::Moon } else { I::Sun }),
        );
        if let Some(name) = &self.user {
            let name = name.clone();
            let busy = self.busy;
            let entity = cx.entity().downgrade();
            controls = controls.child(
                Button::new("account-menu")
                    .icon(I::UserRoundCheck)
                    .w(px(36.))
                    .h(px(36.))
                    .ghost()
                    .bg(rgb(t.control))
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
                controls = controls.child(button(cx, t, "Sign in", true, |s, _| s.login()))
            }
            if self.developer {
                controls = controls.child(button(cx, t, "Dev sign in", false, |s, _| {
                    s.ask("Development user ID", "", |s, id, cx| {
                        s.session(Some(id), cx)
                    });
                }))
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
            .child(
                row()
                    .px_6()
                    .py_3()
                    .flex_wrap()
                    .bg(rgb(t.panel))
                    .justify_between()
                    .child(
                        row()
                            .child(div().text_color(rgb(t.accent)).child(I::Map))
                            .text_lg()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child("Catlas"),
                    )
                    .child(self.auth(cx)),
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
    fn command(&mut self, key: &str, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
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
        let mut bar = col().w(px(64.)).flex_none().p_2().bg(rgb(t.panel));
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
                            s.refresh_tile_layer(cx);
                            s.viewport(cx)
                        } else {
                            s.map
                                .update(cx, |map, cx| map.zoom_at(map.camera.size * 0.5, delta, cx))
                        }
                    })),
            );
        }
        bar
    }
    fn inspector(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let mut panel = col().gap_3();
        let item = self
            .editor
            .selected
            .and_then(|id| self.editor.graph().0.get(&id));
        let kind = item.map(|e| e.geometry_kind).or(self.editor.mode);
        if let Some(e) = item {
            let id = e.key();
            panel = panel.child(
                div()
                    .text_lg()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(format!("{:?}  #{}", e.geometry_kind, e.id)),
            );
            if let (Id::Way(_), Some(Target::Item(target))) = (id, self.hover) {
                match target {
                    Id::Way(_) if id != target => {
                        panel = panel.child(button(cx, t, "Join lines", false, move |s, cx| {
                            s.editor.edit(|g| g.join(id, target));
                            s.changed(cx);
                            if s.editor.graph().0.contains_key(&target) {
                                s.status = "Select lines that share exactly one endpoint.".into()
                            }
                        }))
                    }
                    Id::Node(n) => {
                        panel =
                            panel.child(button(cx, t, "Split at vertex", false, move |s, cx| {
                                let next = s.editor.alloc();
                                s.editor.edit(|g| g.split(id, n, next));
                                s.changed(cx);
                                if !s.editor.graph().0.contains_key(&Id::Way(next)) {
                                    s.status = "Select a single interior vertex on the line.".into()
                                }
                            }))
                    }
                    _ => {}
                }
            }
            if e.geometry_kind == Kind::Node {
                panel = panel
                    .child(label(t, format!("X {}    Z {}", e.geom.x, e.geom.z)))
                    .child(button(
                        cx,
                        t,
                        format!("Height Y   {}", e.geom.y),
                        false,
                        move |s, _| {
                            let old = s.editor.graph().0[&id].geom.y;
                            s.ask("Height Y", &old.to_string(), move |s, v, cx| {
                                if let Ok(y) = v.parse::<f64>()
                                    && y.is_finite()
                                {
                                    s.editor.edit(|g| g.0.get_mut(&id).unwrap().geom.y = y);
                                    s.changed(cx)
                                } else {
                                    s.status = "Height must be a number.".into()
                                }
                            });
                        },
                    ));
            } else {
                panel = panel.child(label(
                    t,
                    "Right-click another line to join, or an interior vertex to split.",
                ))
            }
            panel = panel.child(label(t, "TAGS").mt_4());
            let mut tags = e.tags.clone();
            if let Some(feature) = e.feature() {
                for f in &feature.editor.fields {
                    tags.entry(f.tag.clone()).or_default();
                    if !f.options.is_empty() {
                        panel = panel.child(label(t, f.tag.clone()));
                        let mut options = row().flex_wrap();
                        for opt in &f.options {
                            let key = f.tag.clone();
                            let value = opt.value.clone();
                            let active = tags.get(&key) == Some(&value);
                            options = options.child(button(
                                cx,
                                t,
                                opt.label.get("ja").unwrap_or(&opt.value).clone(),
                                active,
                                move |s, cx| {
                                    s.tag(
                                        id,
                                        key.clone(),
                                        if active { String::new() } else { value.clone() },
                                        cx,
                                    )
                                },
                            ))
                        }
                        panel = panel.child(options)
                    }
                }
            }
            for (k, v) in tags {
                panel = panel.child(button(cx, t, format!("{k}   {v}"), false, move |s, _| {
                    let key = k.clone();
                    s.ask(format!("{k} (empty to remove)"), &v, move |s, value, cx| {
                        s.tag(id, key, value, cx)
                    });
                }));
            }
            panel = panel
                .child(button(cx, t, "+ Add tag", false, move |s, _| {
                    s.ask("Tag name", "", move |s, k, _| {
                        if !k.is_empty() {
                            s.ask(k.clone(), "", move |s, v, cx| s.tag(id, k, v, cx))
                        }
                    });
                }))
                .child(
                    button(cx, t, "Delete feature", false, |s, cx| {
                        s.command("delete", cx)
                    })
                    .danger()
                    .icon(I::Trash),
                );
        } else if let Some(k) = kind {
            panel = panel.child(
                div()
                    .text_lg()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(format!("Draw {k:?}")),
            );
            if k != Kind::Node {
                panel = panel
                    .child(label(
                        t,
                        "Choose vertices on the map. Press Enter to finish.",
                    ))
                    .child(button(cx, t, "Finish", true, |s, cx| {
                        s.command("enter", cx)
                    }))
            }
            panel = panel.child(button(cx, t, "Cancel", false, |s, cx| {
                s.command("escape", cx)
            }));
        } else {
            panel = panel
                .child(
                    div()
                        .text_lg()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child("Inspector"),
                )
                .child(
                    col()
                        .gap_3()
                        .p_4()
                        .rounded_lg()
                        .bg(rgb(t.control))
                        .child(
                            div()
                                .text_color(rgb(t.accent))
                                .text_xl()
                                .child(I::MousePointer2),
                        )
                        .child("Select a feature")
                        .child(label(t, "Click a point, line or area to edit its details.")),
                )
                .child(label(t, "DRAW").mt_4());
            for (name, key) in [("Point", "1"), ("Line", "2"), ("Area", "3")] {
                panel = panel.child(
                    row()
                        .justify_between()
                        .child(name)
                        .child(label(t, key).px_2().py_1().rounded_sm().bg(rgb(t.control))),
                );
            }
            panel = panel.child(label(t, "NAVIGATION").mt_4()).child(label(
                t,
                "Drag to pan. Scroll to zoom. Shift-scroll to pan.",
            ));
        }
        if let Some(kind) = kind {
            panel = panel.child(label(t, "FEATURE TYPE").mt_4());
            for (i, f) in FEATURES
                .iter()
                .enumerate()
                .filter(|(_, f)| f.applies_to.contains(&kind))
            {
                let active = item
                    .and_then(FeatureEntity::feature)
                    .map_or(self.editor.preset == Some(i), |current| current.id == f.id);
                panel = panel.child(button(
                    cx,
                    t,
                    f.display_name["ja"].clone(),
                    active,
                    move |s, cx| {
                        if let Some(id) = s.editor.selected {
                            s.editor.edit(|g| g.0.get_mut(&id).unwrap().assign(f))
                        } else {
                            s.editor.preset = if active { None } else { Some(i) }
                        }
                        s.changed(cx)
                    },
                ));
            }
        }
        panel
    }
    fn tag(&mut self, id: Id, k: String, v: String, cx: &mut Context<Self>) {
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
        let header = row()
            .flex_wrap()
            .flex_none()
            .p_2()
            .bg(rgb(t.panel))
            .child(button(cx, t, "Catlas", false, |s, _| s.navigate("/")))
            .child(
                div()
                    .max_w(px(150.))
                    .truncate()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(self.slug.clone()),
            )
            .child(div().w_2())
            .child(button(cx, t, "Undo", false, |s, cx| s.command("undo", cx)).icon(I::Undo2))
            .child(button(cx, t, "Redo", false, |s, cx| s.command("redo", cx)).icon(I::Redo2))
            .child(
                button(cx, t, "Catlast tiles", self.catlast, Self::toggle_catlast).icon(I::Layers),
            )
            .child(div().flex_1())
            .child(
                button(cx, t, "History", self.panel == Panel::History, |s, cx| {
                    s.show_sidebar = Some(true);
                    s.changesets(cx)
                })
                .icon(I::Clock),
            )
            .child(
                button(
                    cx,
                    t,
                    "Review",
                    self.panel == Panel::Review || self.editor.dirty(),
                    |s, _| {
                        s.show_sidebar = Some(true);
                        s.panel = Panel::Review
                    },
                )
                .icon(I::Check),
            )
            .child(
                Button::new("sidebar")
                    .icon(I::PanelRight)
                    .ghost()
                    .accessibility_label("Toggle sidebar")
                    .tooltip("Toggle sidebar")
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.show_sidebar = Some(!visible);
                        cx.notify()
                    })),
            )
            .child(self.auth(cx));
        let body = match self.panel {
            Panel::Inspect => self.inspector(cx),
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
            .child(div().flex_1().min_w_0().child(self.map.clone()))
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
            .flex()
            .flex_col()
            .child(header)
            .child(main)
            .child(footer)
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
