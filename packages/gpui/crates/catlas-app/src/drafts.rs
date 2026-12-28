use super::*;
use catlas_core::EditorSnapshot;
use catlas_inspector::PendingInputs;
use catlas_ui::icons::IconName as I;
use catlas_ui::{col, label, row};
use gpui::{BoxShadow, Div, FontWeight, MouseButton, Stateful, div, hsla, point, px, rgb, rgba};
use gpui_kit::component::{
    Disableable, Sizable as _,
    button::{Button, ButtonVariants},
};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name=catlasDraft, catch)]
    fn draft(
        action: &str,
        key: &str,
        value: &str,
        summary: &str,
    ) -> Result<js_sys::Promise, JsValue>;
}
pub(super) async fn wait(p: Result<js_sys::Promise, JsValue>) -> Result<String, JsValue> {
    JsFuture::from(p?).await?.as_string().ok_or(JsValue::NULL)
}

#[derive(Serialize, Deserialize)]
struct Snapshot {
    version: u8,
    editor: EditorSnapshot,
    view: [f64; 3],
    inputs: PendingInputs,
    comment: String,
}
#[derive(Deserialize)]
struct Entry {
    id: String,
    revision: u64,
    date: String,
    summary: String,
    locked: bool,
}
#[derive(Default)]
pub(super) struct Drafts {
    scope: String,
    pub picker: bool,
    loading: bool,
    entries: Vec<Entry>,
    pub confirm_discard: Option<String>,
    pub saved: bool,
    pub status: &'static str,
    pub inputs: Option<(PendingInputs, String)>,
    delay: Option<gpui::Task<()>>,
    deadline: Option<gpui::Task<()>>,
    generation: u64,
}

fn dialog_shadow(light: bool) -> Vec<BoxShadow> {
    let alpha = if light { 0.14 } else { 0.42 };
    vec![
        BoxShadow {
            color: hsla(0., 0., 0., alpha),
            offset: point(px(0.), px(24.)),
            blur_radius: px(40.),
            spread_radius: px(-8.),
            inset: false,
        },
        BoxShadow {
            color: hsla(0., 0., 0., alpha * 0.6),
            offset: point(px(0.), px(8.)),
            blur_radius: px(16.),
            spread_radius: px(-4.),
            inset: false,
        },
    ]
}
pub(super) fn listen(cx: &mut Context<Catlas>) {
    let entity = cx.weak_entity();
    let mut app = cx.to_async();
    let handler = Closure::<dyn FnMut()>::new(move || {
        let _ = entity.update(&mut app, |s, cx| {
            if s.drafts.delay.is_some() {
                s.autosave(cx);
            }
        });
    });
    let doc = browser().document().unwrap();
    let _ =
        doc.add_event_listener_with_callback("visibilitychange", handler.as_ref().unchecked_ref());
    let _ =
        browser().add_event_listener_with_callback("pagehide", handler.as_ref().unchecked_ref());
    cx.on_release(move |_, _| {
        let _ = doc.remove_event_listener_with_callback(
            "visibilitychange",
            handler.as_ref().unchecked_ref(),
        );
        let _ = browser()
            .remove_event_listener_with_callback("pagehide", handler.as_ref().unchecked_ref());
    })
    .detach();
}
impl Catlas {
    pub(super) fn reset_drafts(&mut self, cx: &mut Context<Self>) {
        if !self.drafts.scope.is_empty() {
            let _ = draft("close", "", "", "");
        }
        self.drafts = Drafts::default();
        if let Some(user) = &self.shared.user {
            self.drafts.scope = format!("draft:{}:{}:", user.id, self.shared.slug);
            self.list_drafts(cx);
        }
    }
    fn list_drafts(&mut self, cx: &mut Context<Self>) {
        self.drafts.picker = true;
        self.drafts.loading = true;
        self.drafts.confirm_discard = None;
        let scope = self.drafts.scope.clone();
        let request = draft("list", &scope, "", "");
        cx.spawn(async move |this, cx| {
            let data = wait(request)
                .await
                .ok()
                .and_then(|v| serde_json::from_str::<Vec<Entry>>(&v).ok());
            let _ = this.update(cx, |s, cx| {
                if s.drafts.scope != scope {
                    return;
                }
                s.drafts.loading = false;
                match data {
                    Some(rows) => {
                        s.drafts.picker = !rows.is_empty();
                        s.drafts.entries = rows;
                    }
                    None => {
                        s.drafts.picker = false;
                        s.drafts.status = "Draft storage unavailable";
                    }
                }
                cx.notify()
            });
        })
        .detach();
    }
    fn choose(&mut self, index: usize, discard: bool, cx: &mut Context<Self>) {
        if self.shared.busy || self.drafts.loading {
            return;
        }
        let Some(entry) = self.drafts.entries.get(index) else {
            return;
        };
        if entry.locked {
            return;
        }
        self.drafts.confirm_discard = None;
        self.shared.busy = true;
        let request = draft(
            if discard { "discard" } else { "restore" },
            &entry.id,
            &entry.revision.to_string(),
            "",
        );
        cx.spawn(async move |this, cx| {
            let data = wait(request).await;
            let _ = this.update(cx, |s, cx| {
                s.shared.busy = false;
                match data {
                    Ok(_) if discard => s.list_drafts(cx),
                    Ok(raw) if s.restore_draft(&raw, cx) => {}
                    Ok(_) => {
                        let _ = draft("close", "", "", "");
                        s.shared.status = "Cannot read this draft. It has been kept.".into()
                    }
                    Err(_) => {
                        s.shared.status = "Draft unavailable. Check other tabs.".into();
                        s.list_drafts(cx);
                    }
                }
                cx.notify()
            });
        })
        .detach();
        cx.notify()
    }
    fn restore_draft(&mut self, raw: &str, cx: &mut Context<Self>) -> bool {
        let mut editor = if let Ok(snapshot) = serde_json::from_str::<Snapshot>(raw) {
            if snapshot.version != 1 {
                return false;
            }
            let Some(editor) = snapshot.editor.restore() else {
                return false;
            };
            let [x, z, zoom] = snapshot.view;
            self.shared
                .map
                .update(cx, |map, cx| map.set_view(Point::new(x, z), zoom, cx));
            self.drafts.inputs = Some((snapshot.inputs, snapshot.comment));
            editor
        } else if let Ok(legacy) = serde_json::from_str::<Editor>(raw) {
            legacy
        } else {
            return false;
        };
        editor.rebase(std::mem::take(&mut self.shared.editor.base));
        self.shared.editor = editor;
        self.drafts.picker = false;
        self.drafts.saved = true;
        self.drafts.status = "Saved locally";
        self.shared.status.clear();
        self.layers(cx);
        true
    }
    pub(super) fn schedule_draft(&mut self, cx: &mut Context<Self>) {
        if self.shared.busy || self.drafts.picker || self.drafts.scope.is_empty() {
            return;
        }
        let timer = |ms, cx: &mut Context<Self>| {
            let delay = cx.background_executor().timer(Duration::from_millis(ms));
            cx.spawn(async move |this, cx| {
                delay.await;
                let _ = this.update(cx, |s, cx| s.autosave(cx));
            })
        };
        self.drafts.delay = Some(timer(500, cx));
        if self.drafts.deadline.is_none() {
            self.drafts.deadline = Some(timer(5000, cx));
        }
    }
    pub(super) fn flush_draft(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Option<Result<js_sys::Promise, JsValue>> {
        self.drafts.delay = None;
        self.drafts.deadline = None;
        if self.drafts.picker || self.drafts.scope.is_empty() {
            return None;
        }
        let inputs = self.pending_inputs(cx);
        let comment = self.review.comment.read(cx).value().to_string();
        let count = self.shared.editor.changes().len();
        let drawing = !self.shared.editor.draft.is_empty();
        let typing = inputs != PendingInputs::default() || !comment.is_empty();
        let summary = if count > 0 || drawing {
            format!(
                "{count} change{}{}",
                if count == 1 { "" } else { "s" },
                if drawing {
                    " · Drawing in progress"
                } else {
                    ""
                }
            )
        } else if typing {
            "Unfinished input".into()
        } else if self.shared.editor.can_redo() || self.shared.editor.can_undo() {
            "Undo history only".into()
        } else if self.drafts.saved {
            return Some(self.remove_draft());
        } else {
            return None;
        };
        self.drafts.saved = true;
        self.drafts.generation += 1;
        self.drafts.status = "Saving…";
        let c = self.shared.map.read(cx).camera;
        let snapshot = Snapshot {
            version: 1,
            editor: self.shared.editor.snapshot(),
            inputs,
            comment,
            view: [c.center.x, c.center.y, c.zoom],
        };
        Some(
            serde_json::to_string(&snapshot)
                .map_err(|_| JsValue::NULL)
                .and_then(|raw| draft("save", &self.drafts.scope, &raw, &summary)),
        )
    }
    pub(super) fn remove_draft(&mut self) -> Result<js_sys::Promise, JsValue> {
        self.drafts.delay = None;
        self.drafts.deadline = None;
        self.drafts.generation += 1;
        self.drafts.saved = false;
        self.drafts.status = "";
        draft("remove", "", "", "")
    }
    pub(super) fn autosave(&mut self, cx: &mut Context<Self>) {
        let Some(request) = self.flush_draft(cx) else {
            return;
        };
        let generation = self.drafts.generation;
        let scope = self.drafts.scope.clone();
        cx.spawn(async move |this, cx| {
            let ok = wait(request).await.is_ok();
            let _ = this.update(cx, |s, cx| {
                if s.drafts.generation == generation && s.drafts.scope == scope {
                    if !ok {
                        s.drafts.saved = true;
                    }
                    s.drafts.status = if !ok {
                        "Autosave failed"
                    } else if s.drafts.saved {
                        "Saved locally"
                    } else {
                        ""
                    };
                    cx.notify()
                }
            });
        })
        .detach();
        cx.notify()
    }
    pub(super) fn render_draft_status(&self, cx: &mut Context<Self>) -> Option<Div> {
        let status = self.drafts.status;
        if status.is_empty() {
            return None;
        }
        let t = self.theme();
        let err_bg = if self.shared.light {
            0xad253714
        } else {
            0xff968b18
        };
        let err_border = if self.shared.light {
            0xad253744
        } else {
            0xff968b44
        };
        let err_text = if self.shared.light {
            0x991b2c
        } else {
            0xffa69c
        };
        let warn_bg = if self.shared.light {
            0xd17b0f16
        } else {
            0xffbc531a
        };
        let warn_border = if self.shared.light {
            0xd17b0f44
        } else {
            0xffbc5344
        };
        let warn_text = if self.shared.light {
            0x8a4f06
        } else {
            0xffcc70
        };

        let pill = match status {
            "Saved locally" => row()
                .flex_none()
                .h(px(22.))
                .gap_1()
                .px_2()
                .rounded_full()
                .bg(rgb(t.control))
                .border_1()
                .border_color(rgb(t.line))
                .text_xs()
                .child(div().text_color(rgb(t.accent)).child(I::Check))
                .child(div().text_color(rgb(t.muted)).child(status)),
            "Saving…" => row()
                .flex_none()
                .h(px(22.))
                .gap_1()
                .px_2()
                .rounded_full()
                .bg(rgb(t.control))
                .border_1()
                .border_color(rgb(t.line))
                .text_xs()
                .text_color(rgb(t.muted))
                .child(I::Clock)
                .child(status),
            "Autosave failed" => row()
                .flex_none()
                .gap_1p5()
                .child(
                    row()
                        .h(px(22.))
                        .gap_1()
                        .px_2()
                        .rounded_full()
                        .bg(rgba(err_bg))
                        .border_1()
                        .border_color(rgba(err_border))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(err_text))
                        .child(I::TriangleAlert)
                        .child(status),
                )
                .child(
                    Button::new("retry-draft")
                        .xsmall()
                        .icon(I::RefreshCw)
                        .label("Retry")
                        .h(px(22.))
                        .px_2()
                        .rounded_full()
                        .ghost()
                        .bg(rgb(t.control))
                        .border_1()
                        .border_color(rgb(t.line))
                        .disabled(self.shared.busy)
                        .on_click(cx.listener(|s, _, _, cx| s.autosave(cx))),
                ),
            _ => row()
                .flex_none()
                .h(px(22.))
                .gap_1()
                .px_2()
                .rounded_full()
                .bg(rgba(warn_bg))
                .border_1()
                .border_color(rgba(warn_border))
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(warn_text))
                .child(I::TriangleAlert)
                .child(status),
        };
        Some(pill)
    }
    pub(super) fn draft_dialog(&self, width: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme();
        let compact = width < 640.;
        let backdrop = |content: Div| {
            div()
                .id("draft-backdrop")
                .absolute()
                .inset_0()
                .bg(hsla(
                    0.,
                    0.,
                    0.,
                    if self.shared.light { 0.35 } else { 0.58 },
                ))
                .flex()
                .items_center()
                .justify_center()
                .p(px(if compact { 12. } else { 24. }))
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .child(content)
        };
        let badge_bg = if self.shared.light {
            0x0877611a
        } else {
            0x6ee5ba1c
        };
        let badge_border = if self.shared.light {
            0x08776138
        } else {
            0x6ee5ba38
        };
        let badge_text = if self.shared.light {
            0x06604d
        } else {
            0x6ee5ba
        };
        let err_bg = if self.shared.light {
            0xad253714
        } else {
            0xff968b18
        };
        let err_border = if self.shared.light {
            0xad253744
        } else {
            0xff968b44
        };
        let err_text = if self.shared.light {
            0x991b2c
        } else {
            0xffa69c
        };
        let danger_border = if self.shared.light {
            0xd97583
        } else {
            0x803c45
        };
        let warn_bg = if self.shared.light {
            0xd17b0f16
        } else {
            0xffbc531a
        };
        let warn_border = if self.shared.light {
            0xd17b0f44
        } else {
            0xffbc5344
        };
        let warn_text = if self.shared.light {
            0x8a4f06
        } else {
            0xffcc70
        };

        let world_title = self
            .shared
            .worlds
            .first()
            .map(|w| w.name.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.shared.slug)
            .to_owned();

        let icon_badge = || {
            div()
                .w(px(40.))
                .h(px(40.))
                .flex_none()
                .rounded_xl()
                .bg(rgba(badge_bg))
                .border_1()
                .border_color(rgba(badge_border))
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(t.accent))
                .text_lg()
                .child(I::Clock)
        };

        if self.drafts.loading && self.drafts.entries.is_empty() {
            return backdrop(
                col()
                    .w_full()
                    .max_w(px(360.))
                    .items_center()
                    .gap_3()
                    .p_6()
                    .rounded_2xl()
                    .bg(rgb(t.panel))
                    .border_1()
                    .border_color(rgb(t.line))
                    .shadow(dialog_shadow(self.shared.light))
                    .child(icon_badge())
                    .child(
                        col()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.text))
                                    .child("Checking local drafts…"),
                            )
                            .child(label(t, format!("{world_title} · Saved in this browser"))),
                    ),
            );
        }

        let pad_x = px(if compact { 16. } else { 24. });
        let count = self.drafts.entries.len();
        let subtitle = if count > 1 {
            format!("Saved in this browser · {count} drafts")
        } else {
            "Saved in this browser".to_owned()
        };

        let header = row()
            .flex_none()
            .gap_3p5()
            .px(pad_x)
            .py(px(if compact { 16. } else { 20. }))
            .rounded_t_2xl()
            .border_b_1()
            .border_color(rgb(t.line))
            .child(icon_badge())
            .child(
                col()
                    .gap_1()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.text))
                            .child("Restore local edits?"),
                    )
                    .child(
                        row()
                            .flex_wrap()
                            .gap_1p5()
                            .child(
                                div()
                                    .px_2()
                                    .py_0p5()
                                    .rounded_md()
                                    .bg(rgb(t.bg))
                                    .border_1()
                                    .border_color(rgb(t.line))
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(t.text))
                                    .child(world_title),
                            )
                            .child(label(t, subtitle)),
                    ),
            );

        let first_restorable = self.drafts.entries.iter().position(|e| !e.locked);
        let mut list = col()
            .id("drafts")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(pad_x)
            .py_4()
            .gap_2p5();

        if !self.shared.status.is_empty() {
            list = list.child(
                row()
                    .gap_2()
                    .items_start()
                    .px_3p5()
                    .py_2p5()
                    .rounded_xl()
                    .bg(rgba(err_bg))
                    .border_1()
                    .border_color(rgba(err_border))
                    .child(
                        div()
                            .pt_0p5()
                            .text_xs()
                            .text_color(rgb(err_text))
                            .child(I::TriangleAlert),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(rgb(err_text))
                            .child(self.shared.status.clone()),
                    ),
            );
        }

        for (index, entry) in self.drafts.entries.iter().enumerate() {
            let disabled = entry.locked || self.shared.busy || self.drafts.loading;
            let confirming =
                self.drafts.confirm_discard.as_deref() == Some(entry.id.as_str()) && !entry.locked;
            let is_primary = first_restorable == Some(index);
            let summary = if entry.summary.is_empty() {
                "Unsaved edits"
            } else {
                entry.summary.as_str()
            };
            let entry_id = entry.id.clone();

            let mut title_row = row().flex_wrap().gap_1p5().child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(if entry.locked { t.muted } else { t.text }))
                    .child(entry.date.clone()),
            );
            if entry.locked {
                title_row = title_row.child(
                    row()
                        .gap_1()
                        .px_2()
                        .py_0p5()
                        .rounded_full()
                        .bg(rgba(warn_bg))
                        .border_1()
                        .border_color(rgba(warn_border))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(warn_text))
                        .child(I::Clock)
                        .child("Editing in another tab"),
                );
            } else if count > 1 && index == 0 {
                title_row = title_row.child(
                    div()
                        .px_2()
                        .py_0p5()
                        .rounded_full()
                        .bg(rgba(badge_bg))
                        .border_1()
                        .border_color(rgba(badge_border))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(badge_text))
                        .child("Latest"),
                );
            }

            let restore_btn = {
                let btn = Button::new(("restore", index))
                    .label("Restore")
                    .h(px(32.))
                    .px_3p5()
                    .disabled(disabled)
                    .on_click(cx.listener(move |s, _, _, cx| s.choose(index, false, cx)));
                if is_primary {
                    btn.primary()
                } else {
                    btn.ghost()
                        .bg(rgb(t.panel))
                        .border_1()
                        .border_color(rgb(t.line))
                }
            };

            let mut card = col()
                .gap_2p5()
                .p_3p5()
                .rounded_xl()
                .bg(rgb(t.bg))
                .border_1()
                .border_color(rgb(if confirming { danger_border } else { t.line }))
                .child(
                    row()
                        .flex_wrap()
                        .justify_between()
                        .gap_3()
                        .child(
                            col()
                                .flex_1()
                                .min_w(px(180.))
                                .gap_1()
                                .child(title_row)
                                .child(label(t, summary.to_owned())),
                        )
                        .when(!confirming, |r| {
                            r.child(
                                row()
                                    .gap_2()
                                    .flex_none()
                                    .child(
                                        Button::new(("discard", index))
                                            .icon(I::Trash)
                                            .label("Discard")
                                            .h(px(32.))
                                            .px_2p5()
                                            .danger()
                                            .outline()
                                            .disabled(disabled)
                                            .tooltip("Discard local draft")
                                            .accessibility_label("Discard local draft")
                                            .on_click(cx.listener(move |s, _, _, cx| {
                                                if !s.shared.busy && !s.drafts.loading {
                                                    s.drafts.confirm_discard =
                                                        Some(entry_id.clone());
                                                    cx.notify();
                                                }
                                            })),
                                    )
                                    .child(restore_btn),
                            )
                        }),
                );

            if confirming {
                card = card.child(
                    row()
                        .flex_wrap()
                        .justify_between()
                        .gap_2()
                        .p_3()
                        .rounded_lg()
                        .bg(rgb(t.panel))
                        .border_1()
                        .border_color(rgb(danger_border))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(t.text))
                                .child("Permanently discard this local draft?"),
                        )
                        .child(
                            row()
                                .gap_2()
                                .child(
                                    Button::new(("discard-cancel", index))
                                        .label("Cancel")
                                        .h(px(30.))
                                        .ghost()
                                        .bg(rgb(t.control))
                                        .disabled(self.shared.busy || self.drafts.loading)
                                        .on_click(cx.listener(|s, _, _, cx| {
                                            s.drafts.confirm_discard = None;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new(("discard-confirm", index))
                                        .icon(I::Trash)
                                        .label("Discard")
                                        .h(px(30.))
                                        .danger()
                                        .disabled(disabled)
                                        .on_click(cx.listener(move |s, _, _, cx| {
                                            s.choose(index, true, cx)
                                        })),
                                ),
                        ),
                );
            }

            list = list.child(card);
        }

        let footer = row()
            .flex_none()
            .flex_wrap()
            .justify_between()
            .gap_2p5()
            .px(pad_x)
            .py_3p5()
            .rounded_b_2xl()
            .bg(rgb(t.bg))
            .border_t_1()
            .border_color(rgb(t.line))
            .child(
                Button::new("refresh-drafts")
                    .icon(I::RefreshCw)
                    .label("Refresh")
                    .h(px(34.))
                    .px_3()
                    .ghost()
                    .disabled(self.shared.busy || self.drafts.loading)
                    .tooltip("Check for updated drafts")
                    .on_click(cx.listener(|s, _, _, cx| s.list_drafts(cx))),
            )
            .child(
                Button::new("new-draft")
                    .icon(I::Plus)
                    .label("Start new")
                    .h(px(34.))
                    .px_3p5()
                    .ghost()
                    .bg(rgb(t.panel))
                    .border_1()
                    .border_color(rgb(t.line))
                    .disabled(self.shared.busy || self.drafts.loading)
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.drafts.picker = false;
                        s.drafts.confirm_discard = None;
                        s.shared.status.clear();
                        cx.notify()
                    })),
            );

        let dialog = col()
            .w_full()
            .max_w(px(520.))
            .max_h_full()
            .gap_0()
            .bg(rgb(t.panel))
            .border_1()
            .border_color(rgb(t.line))
            .rounded_2xl()
            .shadow(dialog_shadow(self.shared.light))
            .overflow_hidden()
            .child(header)
            .child(list)
            .child(footer);

        backdrop(dialog)
    }
}
