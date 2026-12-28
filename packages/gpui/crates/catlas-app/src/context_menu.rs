use super::*;
use gpui::{Div, Focusable, px};
use gpui_kit::component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use std::time::Duration;
use wasm_bindgen_futures::JsFuture;

#[derive(Clone, Copy)]
enum Action {
    Select(Id),
    Split(Id, i64),
    Join(Id, Id),
}

impl Catlas {
    pub(super) fn map_surface(&self, container: Div, cx: &Context<Self>) -> impl IntoElement {
        let app = cx.entity();
        container
            .child(self.shared.map.clone())
            .context_menu(move |menu, window, cx| {
                let s = app.read(cx);
                let (p, hit, tile) = s.shared.map.read(cx).context_at(window.mouse_position());
                let mut menu = menu.min_w(px(235.)).accessibility_label("Map actions");
                let target = hit
                    .and_then(|i| s.targets.get(i as usize))
                    .map(|t| match *t {
                        Target::Item(id) | Target::Midpoint(id, _) => id,
                    });
                if let Some(id) = target
                    && let Some(e) = s.shared.editor.graph().0.get(&id)
                {
                    let kind = match id {
                        Id::Node(_) => "node",
                        Id::Way(_) => "way",
                    };
                    menu = menu.label(format!("{:?} #{}", e.geometry_kind, id.raw()));
                    if s.shared.user.is_some() && !s.shared.busy && s.shared.editor.mode.is_none() {
                        let item = |name: &'static str, action: Action| {
                            let app = app.downgrade();
                            PopupMenuItem::new(name).on_click(move |_, _, cx| {
                                let _ = app.update(cx, |s, cx| s.apply_map_action(action, cx));
                            })
                        };
                        menu = menu.item(item("Select feature", Action::Select(id)));
                        if let Some(a) = s.shared.editor.selected {
                            let graph = s.shared.editor.graph();
                            if let Id::Node(n) = id
                                && graph.can_split(a, n)
                            {
                                menu = menu.item(item("Split at vertex", Action::Split(a, n)));
                            } else if graph.can_join(a, id) {
                                menu = menu.item(item("Join lines", Action::Join(a, id)));
                            }
                        }
                    }
                    menu = menu
                        .item(copy_item(
                            &app,
                            "Copy feature ID",
                            format!("{kind}/{}", id.raw()),
                        ))
                        .separator();
                }
                menu = menu
                    .label(format!("X {:.1}    Z {:.1}", p.x, p.y))
                    .item(copy_item(
                        &app,
                        "Copy coordinates",
                        format!("{:.1}, {:.1}", p.x, p.y),
                    ));
                if let Some((tile, path)) = tile
                    && let Ok(url) = web_sys::Url::new_with_base(&path, &page_url().href())
                {
                    menu = menu.item(copy_item(
                        &app,
                        format!("Copy tile URL    {}/{}/{}", tile.z, tile.x, tile.y),
                        url.href(),
                    ));
                }
                menu
            })
    }

    fn apply_map_action(&mut self, action: Action, cx: &mut Context<Self>) {
        if self.shared.busy || self.shared.user.is_none() || self.shared.editor.mode.is_some() {
            return;
        }
        self.flush_inspector_drafts(cx);
        let g = self.shared.editor.graph();
        match action {
            Action::Select(id) if g.0.contains_key(&id) => {
                self.shared.editor.selected = Some(id);
                self.show_sidebar = Some(true);
            }
            Action::Split(a, n) if self.shared.editor.selected == Some(a) && g.can_split(a, n) => {
                let next = self.shared.editor.alloc();
                self.shared.editor.edit(|g| g.split(a, n, next));
            }
            Action::Join(a, b) if self.shared.editor.selected == Some(a) && g.can_join(a, b) => {
                if g.0[&a].tags != g.0[&b].tags {
                    let prompt = format!(
                        "Join lines?\n\nThese lines have different tags. Only the tags of the selected line (#{}) will be kept.",
                        a.raw()
                    );
                    if !browser().confirm_with_message(&prompt).unwrap_or(false) {
                        return;
                    }
                }
                self.shared.editor.edit(|g| g.join(a, b));
            }
            _ => return,
        }
        self.changed(cx);
    }
}

fn copy_item(
    app: &gpui::Entity<Catlas>,
    title: impl Into<gpui::SharedString>,
    value: String,
) -> PopupMenuItem {
    let app = app.downgrade();
    PopupMenuItem::new(title).on_click(move |_, _, cx| {
        let _ = app.update(cx, |s, cx| s.copy_text(&value, cx));
    })
}

impl Catlas {
    pub(super) fn copy_text(&mut self, value: &str, cx: &mut Context<Self>) {
        let clipboard = browser().navigator().clipboard();
        let write = (!clipboard.is_undefined() && !clipboard.is_null())
            .then(|| clipboard.write_text(value));
        let task = cx.spawn(async move |this, cx| {
            let success = match write {
                Some(promise) => JsFuture::from(promise).await.is_ok(),
                None => false,
            };
            let _ = this.update(cx, |s, cx| {
                if let Some((text, _)) = &mut s.copy_notice {
                    *text = if success {
                        "Copied to clipboard"
                    } else {
                        "Copy failed. Check clipboard permissions."
                    };
                    cx.notify();
                }
            });
            cx.background_executor().timer(Duration::from_secs(3)).await;
            let _ = this.update(cx, |s, cx| {
                s.copy_notice = None;
                cx.notify();
            });
        });
        self.copy_notice = Some(("Copying…", task));
        cx.notify();
    }
}

pub(super) struct BlueMapMenu {
    position: gpui::Point<gpui::Pixels>,
    menu: gpui::Entity<PopupMenu>,
    _dismiss: gpui::Subscription,
}

impl BlueMapMenu {
    pub(super) fn render(&self) -> impl IntoElement + use<> {
        gpui::deferred(
            gpui::anchored()
                .position(self.position + gpui::point(px(16.), px(0.)))
                .snap_to_window_with_margin(px(8.))
                .child(self.menu.clone()),
        )
        .with_priority(2)
    }
}

impl Catlas {
    pub(super) fn close_bluemap_menu(&mut self, cx: &mut Context<Self>) {
        if self.bluemap_menu.take().is_some() {
            self.shared
                .bluemap
                .update(cx, |v, cx| v.highlight_block(None, cx));
            cx.notify();
        }
    }

    pub(super) fn open_bluemap_menu(
        &mut self,
        position: gpui::Point<gpui::Pixels>,
        block: Option<catlas_bluemap::Vec3>,
        hit: Option<u64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_bluemap_menu(cx);
        let target = hit
            .and_then(|i| self.targets.get(i as usize))
            .map(|t| match *t {
                Target::Item(id) | Target::Midpoint(id, _) => id,
            });
        if !self.shared.view_mode.is_bluemap() || (block.is_none() && target.is_none()) {
            return;
        }
        let app = cx.entity();
        let view = self.shared.bluemap.clone();
        let menu = PopupMenu::build(window, cx, |menu, _, _| {
            let mut menu = menu
                .min_w(px(235.))
                .accessibility_label("BlueMap actions")
                .action_context(self.shared.focus.clone());
            if let Some(id) = target {
                let kind = match id {
                    Id::Node(_) => "node",
                    Id::Way(_) => "way",
                };
                menu = menu.item(copy_item(
                    &app,
                    "Copy feature ID",
                    format!("{kind}/{}", id.raw()),
                ));
                if block.is_some() {
                    menu = menu.separator();
                }
            }
            if let Some(b) = block {
                menu = menu
                    .label(format!("X {}    Y {}    Z {}", b.x, b.y, b.z))
                    .item(copy_item(
                        &app,
                        "Copy coordinates",
                        format!("{} {} {}", b.x, b.y, b.z),
                    ))
                    .item(PopupMenuItem::new("Center here").on_click(move |_, _, cx| {
                        view.update(cx, |v, cx| v.center_block(b, cx));
                    }));
            }
            menu
        });
        let dismiss = cx.subscribe(&menu, |s, _, _: &gpui::DismissEvent, cx| {
            s.close_bluemap_menu(cx)
        });
        menu.focus_handle(cx).focus(window, cx);
        self.shared
            .bluemap
            .update(cx, |v, cx| v.highlight_block(block, cx));
        self.bluemap_menu = Some(BlueMapMenu {
            position,
            menu,
            _dismiss: dismiss,
        });
        cx.notify();
    }
}
