use super::{Catlas, api};
use catlas_api_client::UpdateUsername;
use catlas_ui::{col, floating_shadow, label, row};
use catlas_workspace::WorkspaceHost;
use gpui::{
    Context, Div, Entity, FontWeight, Subscription, Window, div, prelude::*, px, rgb, rgba,
};
use gpui_kit::component::{
    Disableable as _,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
};

pub(super) struct NameDialog {
    input: Entity<InputState>,
    _subscription: Subscription,
    error: Option<&'static str>,
    saving: bool,
}

impl Catlas {
    pub(super) fn open_name_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(user) = &self.shared.user else {
            return;
        };
        if self.shared.busy || self.name_dialog.is_some() {
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx));
        input.update(cx, |state, cx| {
            state.set_value(user.username.clone(), window, cx);
            state.focus(window, cx);
        });
        let subscription = cx.subscribe_in(&input, window, |s, _, event: &InputEvent, w, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                s.submit_name(true, w, cx);
            }
        });
        self.name_dialog = Some(NameDialog {
            input,
            _subscription: subscription,
            error: None,
            saving: false,
        });
        cx.notify();
    }

    pub(super) fn submit_name(&mut self, save: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = &mut self.name_dialog else {
            return;
        };
        if dialog.saving {
            return;
        }
        if !save && !self.username_setup_pending {
            self.name_dialog = None;
            self.shared.focus.focus(window, cx);
            cx.notify();
            return;
        }
        let name = save.then(|| dialog.input.read(cx).value().to_string());
        if name
            .as_deref()
            .is_some_and(|value| !UpdateUsername::valid_name(value))
        {
            dialog.error = Some("Use 1–64 characters without control characters.");
            dialog.input.update(cx, |state, cx| state.focus(window, cx));
            cx.notify();
            return;
        }
        dialog.saving = true;
        dialog.error = None;
        let input_id = dialog.input.entity_id();
        self.shared.focus.focus(window, cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = api::client()
                .update_username(&UpdateUsername {
                    username: name.into(),
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                let Some(dialog) = &mut s.name_dialog else {
                    return;
                };
                if dialog.input.entity_id() != input_id {
                    return;
                }
                dialog.saving = false;
                match result {
                    Ok(info) => {
                        let Some(user) = info
                            .user
                            .into_inner()
                            .filter(|u| s.shared.user.as_ref().is_some_and(|old| old.id == u.id))
                        else {
                            dialog.error = Some("Account changed. Reload to continue.");
                            cx.notify();
                            return;
                        };
                        for world in &mut s.shared.worlds {
                            if world.creator_id == Some(user.id) {
                                world.created_by = Some(user.username.clone());
                            }
                        }
                        for change in &mut s.history.entries {
                            if change.editor_id == user.id {
                                change.editor = user.username.clone();
                            }
                        }
                        s.shared.user = Some(user);
                        s.username_setup_pending = false;
                        s.name_dialog = None;
                    }
                    Err(e) if e.status() == Some(401) => {
                        dialog.error = Some("Session expired. Sign in again to continue.");
                        s.username_setup_pending = false;
                    }
                    Err(_) => {
                        dialog.error = Some("Couldn’t save. Check your connection and try again.")
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn render_name_dialog(&self, dialog: &NameDialog, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let first = self.username_setup_pending;
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x08111a99))
            .flex()
            .items_center()
            .justify_center()
            .p_3()
            .child(
                col()
                    .w_full()
                    .max_w(px(420.))
                    .p_5()
                    .gap_4()
                    .rounded_xl()
                    .bg(rgb(t.panel))
                    .border_1()
                    .border_color(rgb(t.line))
                    .shadow(floating_shadow(self.shared.light))
                    .child(
                        col()
                            .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(
                                if first {
                                    "Choose your display name"
                                } else {
                                    "Edit display name"
                                },
                            ))
                            .child(
                                div()
                                    .text_color(rgb(t.muted))
                                    .child("This name appears on your worlds and in edit history."),
                            ),
                    )
                    .child(
                        col()
                            .child(div().font_weight(FontWeight::MEDIUM).child("Display name"))
                            .child(Input::new(&dialog.input).disabled(dialog.saving))
                            .child(label(t, "1–64 characters"))
                            .when_some(dialog.error, |d, e| {
                                d.child(
                                    div()
                                        .text_color(rgb(if self.shared.light {
                                            0x991b2c
                                        } else {
                                            0xffa69c
                                        }))
                                        .child(e),
                                )
                            }),
                    )
                    .child(
                        row()
                            .justify_end()
                            .child(
                                Button::new("cancel-name")
                                    .ghost()
                                    .label(if first { "Skip" } else { "Cancel" })
                                    .disabled(dialog.saving)
                                    .on_click(
                                        cx.listener(|s, _, w, cx| s.submit_name(false, w, cx)),
                                    ),
                            )
                            .child(
                                Button::new("save-name")
                                    .primary()
                                    .label("Save")
                                    .disabled(dialog.saving)
                                    .on_click(
                                        cx.listener(|s, _, w, cx| s.submit_name(true, w, cx)),
                                    ),
                            ),
                    ),
            )
    }
}
