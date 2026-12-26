use super::*;
use gpui::{Div, px};
use gpui_kit::component::menu::{ContextMenuExt, PopupMenuItem};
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
            .child(self.map.clone())
            .context_menu(move |menu, window, cx| {
                let s = app.read(cx);
                let (p, hit, tile) = s.map.read(cx).context_at(window.mouse_position());
                let mut menu = menu.min_w(px(235.)).accessibility_label("Map actions");
                let target = hit
                    .and_then(|i| s.targets.get(i as usize))
                    .map(|t| match *t {
                        Target::Item(id) | Target::Midpoint(id, _) => id,
                    });
                if let Some(id) = target
                    && let Some(e) = s.editor.graph().0.get(&id)
                {
                    let kind = match id {
                        Id::Node(_) => "node",
                        Id::Way(_) => "way",
                    };
                    menu = menu.label(format!("{:?} #{}", e.geometry_kind, id.raw()));
                    if s.user.is_some() && !s.busy && s.editor.mode.is_none() {
                        let item = |name: &'static str, action: Action| {
                            let app = app.downgrade();
                            PopupMenuItem::new(name).on_click(move |_, _, cx| {
                                let _ = app.update(cx, |s, cx| s.apply_map_action(action, cx));
                            })
                        };
                        menu = menu.item(item("Select feature", Action::Select(id)));
                        if let Some(a) = s.editor.selected {
                            let graph = s.editor.graph();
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
        if self.busy || self.user.is_none() || self.editor.mode.is_some() {
            return;
        }
        self.flush_inspector_drafts(cx);
        let g = self.editor.graph();
        match action {
            Action::Select(id) if g.0.contains_key(&id) => {
                self.editor.selected = Some(id);
                self.show_sidebar = Some(true);
            }
            Action::Split(a, n) if self.editor.selected == Some(a) && g.can_split(a, n) => {
                let next = self.editor.alloc();
                self.editor.edit(|g| g.split(a, n, next));
            }
            Action::Join(a, b) if self.editor.selected == Some(a) && g.can_join(a, b) => {
                if g.0[&a].tags != g.0[&b].tags {
                    let prompt = format!(
                        "Join lines?\n\nThese lines have different tags. Only the tags of the selected line (#{}) will be kept.",
                        a.raw()
                    );
                    if !browser().confirm_with_message(&prompt).unwrap_or(false) {
                        return;
                    }
                }
                self.editor.edit(|g| g.join(a, b));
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
