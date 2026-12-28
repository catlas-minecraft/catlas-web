use super::*;
use catlas_api_client::{
    ApiError, CatlasApiClient, ChangesetInput, ChangesetUploadDiffResult, ChangesetUploadRequest,
    CreateSession, WorldInput,
};
use serde::de::DeserializeOwned;
use std::time::Duration;

thread_local! {
    static CLIENT: CatlasApiClient =
        CatlasApiClient::from_origin(page_url().origin()).expect("valid browser origin");
}

pub(super) fn client() -> CatlasApiClient {
    CLIENT.with(Clone::clone)
}

fn format_public_error(error: ApiError) -> String {
    if error.is_offline() {
        "No saved map. Open a world while online, then retry.".into()
    } else if let Some(status) = error.status() {
        format!("HTTP {status}")
    } else {
        error.to_string()
    }
}

async fn publish(
    owner: i64,
    slug: String,
    comment: String,
    payload: ChangesetUploadRequest,
) -> Result<ChangesetUploadDiffResult, String> {
    let api = client();
    if api
        .session()
        .await
        .map_err(|e| e.to_string())?
        .user
        .into_inner()
        .is_none_or(|u| u.id != owner)
    {
        return Err("Sign in with the account that owns this draft before publishing.".into());
    }
    let created = api
        .create_changeset(
            &slug,
            &ChangesetInput {
                comment: Some(comment),
            },
        )
        .await
        .map_err(|e| e.to_string())?;
    let id = created.id;
    let result = async {
        let diff = api
            .upload_changeset(&slug, id, &payload)
            .await
            .map_err(|e| e.to_string())?;
        api.publish_changeset(&slug, id)
            .await
            .map_err(|e| e.to_string())?;
        Ok(diff)
    }
    .await;
    if result.is_err() {
        let _ = api.abandon_changeset(&slug, id).await;
    }
    result
}

impl Catlas {
    fn set_user(&mut self, user: Option<User>, cx: &mut Context<Self>) {
        let changed = self.shared.user.as_ref().map(|u| u.id) != user.as_ref().map(|u| u.id);
        if changed {
            self.name_dialog = None;
            self.username_setup_pending = false;
        }
        self.shared.user = user;
        if !changed {
            return;
        }
        if self.shared.slug.is_empty() {
            self.home.form = None;
            self.shared.status.clear();
            return;
        }
        // Only carry published geometry across account changes.
        let base = std::mem::take(&mut self.shared.editor.base);
        self.shared.editor = Editor::default();
        self.reset_drafts(cx);
        self.shared.editor.rebase(base);
        self.resizing = false;
        self.show_sidebar = None;
        self.review.clear_comment = true;
        self.review.publish_error = None;
        self.history.reset();
        self.changed(cx);
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.shared.offline {
            let _ = browser().location().reload();
            return;
        }
        if !browser().navigator().on_line() {
            self.enter_offline(cx);
        }
        if self.shared.standalone {
            return self.refresh_static(cx);
        }
        let slug = self.shared.slug.clone();
        if slug.is_empty() {
            self.home.loading = true;
            self.home.load_error = None;
            cx.notify();
        }
        if !self.shared.offline {
            cx.spawn(async move |this, cx| {
                let api = client();
                let config = api.auth_config().await.unwrap_or_default();
                let session = api.session().await.ok();
                let _ = this.update(cx, |s, cx| {
                    if s.shared.offline {
                        return;
                    }
                    let pending = session
                        .as_ref()
                        .is_some_and(|info| info.username_setup_pending);
                    s.set_user(session.and_then(|info| info.user.into_inner()), cx);
                    s.username_setup_pending = pending;
                    s.shared.oidc = config.oidc_enabled;
                    s.developer = config.developer_auth_enabled;
                    cx.notify()
                });
            })
            .detach();
        }
        cx.spawn(async move |this, cx| {
            let api = client();
            let response: Result<(Vec<WorldEntry>, bool), String> = if slug.is_empty() {
                api.list_worlds_public()
                    .await
                    .map(|res| {
                        (
                            res.data.into_iter().map(WorldEntry::from).collect(),
                            res.offline,
                        )
                    })
                    .map_err(format_public_error)
            } else {
                api.get_world_public(&slug)
                    .await
                    .map(|res| (vec![WorldEntry::from(res.data)], res.offline))
                    .map_err(format_public_error)
            };
            let _ = this.update(cx, |s, cx| {
                s.home.loading = false;
                match response {
                    Ok((worlds, offline)) => {
                        if offline {
                            s.enter_offline(cx);
                        }
                        s.shared.worlds = worlds;
                        if !slug.is_empty() {
                            if s.shared
                                .worlds
                                .first()
                                .is_some_and(|w| w.config_url.is_none())
                            {
                                view_url::clear(Some(&slug));
                                s.resuming = false;
                                s.remember_view(cx);
                            }
                            s.refresh_tile_layer(cx);
                        }
                    }
                    Err(e) => s.unavailable(e),
                }
                cx.notify()
            });
        })
        .detach()
    }

    pub fn viewport(&mut self, cx: &mut Context<Self>) {
        if self.shared.offline
            || self.shared.standalone
            || self.shared.slug.is_empty()
            || self.shared.busy
            || (self.shared.view_mode == ViewMode::Tiles2D && self.shared.camera.size.x == 0.)
        {
            return;
        }
        self.request_id += 1;
        self.pending_viewport = None;
        let id = self.request_id;
        let bbox = if self.shared.view_mode.is_bluemap() {
            self.shared.bluemap.read(cx).camera().visible_xz_bbox()
        } else {
            self.shared.camera.bbox()
        };
        let slug = self.shared.slug.clone();
        let delay = cx.background_executor().timer(Duration::from_millis(140));
        self.load = Some(cx.spawn(async move |this, cx| {
            delay.await;
            let data = client().viewport(&slug, bbox, false).await.map_err(|err| {
                if err.status() == Some(502) {
                    "World data API unavailable (502). Map tiles load separately.".into()
                } else {
                    err.to_string()
                }
            });
            let _ = this.update(cx, |s, cx| {
                if id != s.request_id || s.shared.busy {
                    return;
                }
                match data {
                    Ok(v) => {
                        // Don't replace the active hit target while a vertex is held.
                        s.pending_viewport = Some(v);
                        if !s.shared.map.read(cx).dragging() {
                            s.layers(cx)
                        }
                    }
                    Err(e) => s.shared.status = e,
                }
                cx.notify()
            });
        }));
    }

    pub fn navigate(&mut self, url: &str) {
        let _ = browser().location().assign(url);
    }
    pub fn back_to_worlds(&mut self, cx: &mut Context<Self>) {
        let url = self.world_url("");
        let Some(p) = self.flush_draft(cx) else {
            return self.navigate(&url);
        };
        self.shared.busy = true;
        cx.spawn(async move |this, cx| {
            let ok = drafts::wait(p).await.is_ok();
            let _ = this.update(cx, |s, cx| {
                s.shared.busy = false;
                if ok {
                    s.navigate(&url)
                } else {
                    s.drafts.status = "Autosave failed";
                    s.shared.status = "Navigation cancelled.".into();
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn login(&mut self) {
        let path = browser().location().pathname().unwrap_or_default();
        let target = format!("{path}{}", page_url().hash());
        let url = client().oidc_login_url(Some(&target));
        self.navigate(&url)
    }

    pub fn session(&mut self, dev_user: Option<String>, cx: &mut Context<Self>) {
        let logout = dev_user.is_none();
        let pending = if logout { self.flush_draft(cx) } else { None };
        self.shared.busy = true;
        cx.spawn(async move |this, cx| {
            if let Some(p) = pending
                && drafts::wait(p).await.is_err()
            {
                let _ = this.update(cx, |s, cx| {
                    s.shared.busy = false;
                    s.drafts.status = "Autosave failed";
                    s.shared.status = "Sign out cancelled.".into();
                    cx.notify()
                });
                return;
            }
            let api = client();
            let result = match dev_user {
                Some(user_id) => api
                    .create_dev_session(&CreateSession { user_id })
                    .await
                    .map(|_| ()),
                None => api.delete_session().await,
            };
            let _ = this.update(cx, |s, cx| {
                s.shared.busy = false;
                match result {
                    Ok(()) if logout => s.set_user(None, cx),
                    Ok(()) => s.refresh(cx),
                    Err(e) => s.shared.status = e.to_string(),
                }
                cx.notify()
            });
        })
        .detach()
    }

    pub fn create(
        &mut self,
        name: String,
        slug: String,
        tiles: String,
        bluemap_url: String,
        bluemap_map: String,
        cx: &mut Context<Self>,
    ) {
        if !(1..=128).contains(&name.chars().count()) {
            self.shared.status = "Enter a world name of 1–128 characters.".into();
            return;
        }
        if !slug_ok(&slug) {
            self.shared.status =
                "Use 1–64 lowercase letters or digits, separated by single hyphens.".into();
            return;
        }
        let valid_url = |raw: &str| {
            let valid_path = raw.starts_with('/') && !raw.starts_with("//");
            let valid_http = web_sys::Url::new(raw).is_ok_and(|u| {
                matches!(u.protocol().as_str(), "http:" | "https:") && !u.host().is_empty()
            });
            (valid_path || valid_http)
                && raw.len() <= 2048
                && !raw.contains(['{', '}', '\\'])
                && !raw.contains(char::is_whitespace)
        };
        let config_url = tiles.trim().to_owned();
        if !valid_url(&config_url) {
            self.shared.status =
                "Enter an HTTP(S) URL or a path starting with / (max 2048 bytes).".into();
            return;
        }
        let bm_url_trimmed = bluemap_url.trim().to_owned();
        let bluemap_url = if bm_url_trimmed.is_empty() {
            None
        } else {
            if !valid_url(&bm_url_trimmed) {
                self.shared.status =
                    "BlueMap URL must be an HTTP(S) URL or a path starting with /.".into();
                return;
            }
            Some(bm_url_trimmed)
        };
        let bm_map_trimmed = bluemap_map.trim().to_owned();
        let bluemap_map = if bm_map_trimmed.is_empty() {
            None
        } else {
            if bm_map_trimmed.len() > 128
                || bm_map_trimmed.contains(['/', '\\'])
                || bm_map_trimmed.contains("..")
                || bm_map_trimmed
                    .chars()
                    .any(|c| c.is_control() || c.is_whitespace())
            {
                self.shared.status =
                    "BlueMap map ID must not contain slashes, spaces, or '..'.".into();
                return;
            }
            Some(bm_map_trimmed)
        };
        let input = WorldInput {
            name,
            slug: slug.clone(),
            config_url,
            bluemap_url,
            bluemap_map,
        };
        self.shared.status.clear();
        self.shared.busy = true;
        cx.spawn(async move |this, cx| {
            let result = client().create_world(&input).await;
            let _ = this.update(cx, |s, cx| {
                s.shared.busy = false;
                match result {
                    Ok(_) => s.navigate(&format!("/worlds/{slug}")),
                    Err(e) => s.shared.status = e.to_string(),
                }
                cx.notify()
            });
        })
        .detach()
    }

    pub fn save(&mut self, comment: String, cx: &mut Context<Self>) {
        if self.shared.busy
            || !self.shared.editor.dirty()
            || !self.shared.editor.graph().validate().is_empty()
            || !self.shared.editor.draft.is_empty()
        {
            self.shared.status =
                "Finish drawing and resolve validation errors before publishing.".into();
            return;
        }
        let Some(owner) = self.shared.user.as_ref().map(|u| u.id) else {
            return;
        };
        self.request_id += 1;
        self.shared.busy = true;
        self.review.publish_error = None;
        self.shared.status = "Publishing…".into();
        let slug = self.shared.slug.clone();
        let payload = self.shared.editor.upload_request();
        let pending = self.flush_draft(cx);
        cx.spawn(async move |this, cx| {
            let saved = if let Some(p) = pending {
                drafts::wait(p).await.is_ok()
            } else {
                true
            };
            let result = publish(owner, slug, comment, payload).await;
            let mut cleanup = None;
            let _ = this.update(cx, |s, cx| {
                s.shared.busy = false;
                match result {
                    Ok(diff) => {
                        s.shared.editor.published(diff);
                        cleanup = Some(s.remove_draft());
                        s.layers(cx);
                        s.review.clear_comment = true;
                        s.review.publish_error = None;
                        s.shared.status = "Changes published".into();
                        s.shared.panel = Panel::Inspect;
                        s.viewport(cx)
                    }
                    Err(e) => {
                        s.review.publish_error = Some(e.clone());
                        s.shared.status = e;
                        s.drafts.status = if saved {
                            "Saved locally"
                        } else {
                            "Autosave failed"
                        };
                    }
                }
                cx.notify()
            });
            if let Some(p) = cleanup
                && drafts::wait(p).await.is_err()
            {
                let _ = this.update(cx, |s, cx| {
                    s.drafts.status = "Published. Local draft removal failed.";
                    cx.notify();
                });
            }
        })
        .detach()
    }
}

// Public map reads are credential-free. The worker handles network fallback.
pub(super) async fn public_json<T: DeserializeOwned>(
    url: &str,
    config_for: Option<&str>,
) -> Result<(T, String, bool), String> {
    use wasm_bindgen_futures::JsFuture;
    let init = web_sys::RequestInit::new();
    init.set_credentials(web_sys::RequestCredentials::Omit);
    if let Some(slug) = config_for {
        let headers = web_sys::Headers::new().map_err(|_| "Invalid headers")?;
        headers
            .set(
                "Accept",
                &format!("application/json, application/x-catlas-config-{slug};q=0"),
            )
            .map_err(|_| "Invalid world")?;
        init.set_headers_headers(&headers);
    }
    let response: web_sys::Response = JsFuture::from(browser().fetch_with_str_and_init(url, &init))
        .await
        .map_err(|_| "Download failed")?
        .unchecked_into();
    let offline = response.headers().has("X-Catlas-Offline").unwrap_or(false);
    if !response.ok() {
        return Err(if offline {
            "No saved map. Open a world while online, then retry.".into()
        } else {
            format!("HTTP {}", response.status())
        });
    }
    let text = JsFuture::from(response.text().map_err(|_| "Missing body")?)
        .await
        .map_err(|_| "Read failed")?
        .as_string()
        .unwrap_or_default();
    Ok((
        serde_json::from_str(&text).map_err(|e| e.to_string())?,
        response.url(),
        offline,
    ))
}

pub(super) struct LoadedWorldConfig {
    pub(super) tiles: Option<TileLayer>,
    pub(super) bluemap: Option<BlueMapSource>,
}

pub(super) async fn load_world_config(url: &str, slug: &str) -> Result<LoadedWorldConfig, String> {
    let (config, base, _) = public_json::<catlas_map::WorldConfig>(url, Some(slug)).await?;
    let (tiles, bluemap) = config.into_sources().map_err(str::to_owned)?;
    let tiles = match tiles {
        Some(mut layer) => {
            let resolved = web_sys::Url::new_with_base(&layer.template, &base)
                .map_err(|_| "Invalid tile URL")?;
            if !matches!(resolved.protocol().as_str(), "http:" | "https:") {
                return Err("Invalid tile protocol".into());
            }
            layer.template = resolved.href().replace("%7B", "{").replace("%7D", "}");
            Some(layer)
        }
        None => None,
    };
    let bluemap = match bluemap {
        Some(bm) => {
            let resolved =
                web_sys::Url::new_with_base(&bm.url, &base).map_err(|_| "Invalid BlueMap URL")?;
            if !matches!(resolved.protocol().as_str(), "http:" | "https:") {
                return Err("Invalid BlueMap protocol".into());
            }
            Some(BlueMapSource::new(resolved.href(), bm.map))
        }
        None => None,
    };
    Ok(LoadedWorldConfig { tiles, bluemap })
}

impl Catlas {
    pub(super) fn unavailable(&mut self, error: String) {
        if self.resuming {
            view_url::clear(Some(&self.shared.slug));
            let _ = browser().location().replace(&self.world_url(""));
        } else if self.shared.slug.is_empty() {
            self.shared.worlds.clear();
            self.home.load_error = Some(error);
        } else {
            self.shared.status = error;
        }
    }

    pub(super) fn enter_offline(&mut self, cx: &mut Context<Self>) {
        if self.shared.offline {
            return;
        }
        // A failed refresh must not discard work from a live editing session.
        if self.shared.user.is_some()
            && (self.shared.editor.dirty()
                || !self.shared.editor.draft.is_empty()
                || self.shared.busy
                || self.home.form.is_some())
        {
            self.shared.status = "Connection lost. Reconnect to continue.".into();
            return;
        }
        self.shared.offline = true;
        self.shared.user = None;
        self.name_dialog = None;
        self.username_setup_pending = false;
        self.reset_drafts(cx);
        self.shared.oidc = false;
        self.developer = false;
        self.load = None;
        self.pending_viewport = None;
        self.shared.editor = Editor::default();
        self.layers(cx);
    }
}
