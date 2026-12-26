use super::*;
use catlas_core::{UploadResult, Viewport};
use reqwest::{Client, Method, Response};
use serde::de::DeserializeOwned;
use std::time::Duration;

thread_local! {
    static CLIENT: Client = Client::new();
}

async fn request(method: Method, path: &str, body: Option<Value>) -> Result<Response, String> {
    let url = format!("{}/api/{path}", page_url().origin());
    let mut builder = CLIENT.with(|client| client.request(method, url));
    if let Some(payload) = body {
        builder = builder.json(&payload);
    }
    let response = builder
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;
    let status = response.status().as_u16();
    if !response.status().is_success() {
        if status == 502 && path.contains("/viewport?") {
            return Err("World data API unavailable (502). Map tiles load separately.".into());
        }
        let text = response.text().await.unwrap_or_default();
        return Err(format!(
            "{status} {path}: {}",
            text.chars().take(160).collect::<String>()
        ));
    }
    Ok(response)
}

async fn json_request<T: DeserializeOwned>(
    method: Method,
    path: &str,
    body: Option<Value>,
) -> Result<T, String> {
    request(method, path, body)
        .await?
        .json()
        .await
        .map_err(|e| format!("{path}: {e}"))
}

async fn get(path: &str) -> Result<Value, String> {
    json_request(Method::GET, path, None).await
}
async fn publish(slug: String, comment: String, payload: Value) -> Result<UploadResult, String> {
    if get("auth/session").await?["user"].is_null() {
        return Err("Sign in before publishing.".into());
    }
    let collection = format!("worlds/{slug}/changesets");
    let created: Value =
        json_request(Method::POST, &collection, Some(json!({"comment":comment}))).await?;
    let id = created["id"].as_i64().ok_or("Missing changeset ID")?;
    let path = format!("{collection}/{id}");
    let result = async {
        let diff: UploadResult =
            json_request(Method::POST, &format!("{path}/upload"), Some(payload)).await?;
        request(Method::POST, &format!("{path}/publish"), None).await?;
        Ok(diff)
    }
    .await;
    if result.is_err() {
        let _ = request(Method::POST, &format!("{path}/abandon"), None).await;
    }
    result
}
impl Catlas {
    fn set_user(&mut self, user: Option<SessionUser>, cx: &mut Context<Self>) {
        let changed = self.user.as_ref().map(|u| u.id) != user.as_ref().map(|u| u.id);
        self.user = user;
        if !changed {
            return;
        }
        if self.slug.is_empty() {
            self.world_form = None;
            self.status.clear();
            return;
        }
        // Only carry published geometry across account changes.
        let base = std::mem::take(&mut self.editor.base);
        self.editor = self
            .user
            .as_ref()
            .and_then(|u| {
                let key = format!("draft:{}:{}", u.id, self.slug);
                let data = storage()?.get_item(&key).ok()??;
                serde_json::from_str(&data).ok()
            })
            .unwrap_or_default();
        self.editor.rebase(base);
        self.resizing = false;
        self.show_sidebar = None;
        self.review.clear_comment = true;
        self.review.publish_error = None;
        self.history.clear();
        self.changed(cx);
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.offline {
            let _ = browser().location().reload();
            return;
        }
        if !browser().navigator().on_line() {
            self.enter_offline(cx);
        }
        if self.standalone {
            return self.refresh_static(cx);
        }
        let slug = self.slug.clone();
        if slug.is_empty() {
            self.home.loading = true;
            self.home.load_error = None;
            cx.notify();
        }
        if !self.offline {
            cx.spawn(async move |this, cx| {
                let config = get("auth/config").await.unwrap_or_default();
                let session = get("auth/session").await.unwrap_or_default();
                let _ = this.update(cx, |s, cx| {
                    if s.offline {
                        return;
                    }
                    let user = &session["user"];
                    s.set_user(
                        user["id"]
                            .as_i64()
                            .zip(user["username"].as_str())
                            .map(|(id, name)| SessionUser {
                                id,
                                name: name.to_owned(),
                            }),
                        cx,
                    );
                    s.oidc = config["oidcEnabled"] == true;
                    s.developer = config["developerAuthEnabled"] == true;
                    cx.notify()
                });
            })
            .detach();
        }
        cx.spawn(async move |this, cx| {
            let path = if slug.is_empty() {
                "/api/worlds".into()
            } else {
                format!("/api/worlds/{slug}")
            };
            let response = public_json::<Value>(&path, None).await;
            let _ = this.update(cx, |s, cx| {
                s.home.loading = false;
                match response {
                    Ok((data, _, offline)) => {
                        if offline {
                            s.enter_offline(cx);
                        }
                        s.worlds = data.as_array().cloned().unwrap_or_else(|| vec![data]);
                        if !slug.is_empty() {
                            if s.worlds.first().is_some_and(|w| w["configUrl"].is_null()) {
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
        if self.offline
            || self.standalone
            || self.slug.is_empty()
            || self.busy
            || self.camera.size.x == 0.
        {
            return;
        }
        self.request_id += 1;
        self.pending_viewport = None;
        let id = self.request_id;
        let [x, z, a, b] = self.camera.bbox();
        let url = format!(
            "worlds/{}/viewport?bbox={x},{z},{a},{b}&includeRelations=false",
            self.slug
        );
        let delay = cx.background_executor().timer(Duration::from_millis(140));
        self.load = Some(cx.spawn(async move |this, cx| {
            delay.await;
            let data = json_request::<Viewport>(Method::GET, &url, None).await;
            let _ = this.update(cx, |s, cx| {
                if id != s.request_id || s.busy {
                    return;
                }
                match data {
                    Ok(v) => {
                        // Don't replace the active hit target while a vertex is held.
                        s.pending_viewport = Some(v);
                        if !s.map.read(cx).dragging() {
                            s.layers(cx)
                        }
                    }
                    Err(e) => s.status = e,
                }
                cx.notify()
            });
        }));
    }
    pub fn changesets(&mut self, cx: &mut Context<Self>) {
        self.panel = Panel::History;
        let path = format!("worlds/{}/changesets", self.slug);
        cx.spawn(async move |this, cx| {
            let data = get(&path).await;
            let _ = this.update(cx, |s, cx| {
                match data {
                    Ok(list) => s.history = list.as_array().cloned().unwrap_or_default(),
                    Err(e) => s.status = e,
                }
                cx.notify()
            });
        })
        .detach()
    }
    pub fn stash(&mut self) -> bool {
        if self.standalone || self.slug.is_empty() {
            return true;
        }
        let Some(user) = &self.user else { return true };
        let key = format!("draft:{}:{}", user.id, self.slug);
        if !self.editor.dirty() && self.editor.draft.is_empty() {
            if let Some(store) = storage() {
                let _ = store.remove_item(&key);
            }
            return true;
        }
        let ok = storage().is_some_and(|s| {
            serde_json::to_string(&self.editor).is_ok_and(|json| s.set_item(&key, &json).is_ok())
        });
        if !ok {
            self.status = "Unable to preserve edits. Navigation cancelled.".into()
        }
        ok
    }
    pub fn navigate(&mut self, url: &str) {
        if self.stash() {
            let _ = browser().location().assign(url);
        }
    }
    pub fn login(&mut self) {
        let path = browser().location().pathname().unwrap_or_default();
        let target = js_sys::encode_uri_component(&format!("{path}{}", page_url().hash()));
        self.navigate(&format!("/api/auth/oidc/login?returnTo={target}"))
    }
    pub fn session(&mut self, dev_user: Option<String>, cx: &mut Context<Self>) {
        let logout = dev_user.is_none();
        if logout && !self.slug.is_empty() {
            self.flush_inspector_drafts(cx);
            if !self.stash() {
                return;
            }
        }
        self.busy = true;
        cx.spawn(async move |this, cx| {
            let result = request(
                if logout { Method::DELETE } else { Method::POST },
                "auth/session",
                dev_user.map(|id| json!({"userId":id})),
            )
            .await;
            let _ = this.update(cx, |s, cx| {
                s.busy = false;
                match result {
                    Ok(_) if logout => s.set_user(None, cx),
                    Ok(_) => s.refresh(cx),
                    Err(e) => s.status = e,
                }
                cx.notify()
            });
        })
        .detach()
    }
    pub fn create(&mut self, name: String, slug: String, tiles: String, cx: &mut Context<Self>) {
        if !(1..=128).contains(&name.chars().count()) {
            self.status = "Enter a world name of 1–128 characters.".into();
            return;
        }
        if !slug_ok(&slug) {
            self.status =
                "Use 1–64 lowercase letters or digits, separated by single hyphens.".into();
            return;
        }
        let mut body = json!({"name":name,"slug":slug});
        {
            let url = tiles.trim().to_owned();
            let valid_path = url.starts_with('/') && !url.starts_with("//");
            let valid_http = web_sys::Url::new(&url).is_ok_and(|u| {
                matches!(u.protocol().as_str(), "http:" | "https:") && !u.host().is_empty()
            });
            if !(valid_path || valid_http)
                || tiles.len() > 2048
                || url.contains(['{', '}', '\\'])
                || url.contains(char::is_whitespace)
            {
                self.status =
                    "Enter an HTTP(S) URL or a path starting with / (max 2048 bytes).".into();
                return;
            }
            body["configUrl"] = json!(url);
        }
        self.status.clear();
        self.busy = true;
        cx.spawn(async move |this, cx| {
            let result = request(Method::POST, "worlds", Some(body)).await;
            let _ = this.update(cx, |s, cx| {
                s.busy = false;
                match result {
                    Ok(_) => s.navigate(&format!("/worlds/{slug}")),
                    Err(e) => s.status = e,
                }
                cx.notify()
            });
        })
        .detach()
    }
    pub fn save(&mut self, comment: String, cx: &mut Context<Self>) {
        if self.busy
            || !self.editor.dirty()
            || !self.editor.graph().validate().is_empty()
            || !self.editor.draft.is_empty()
        {
            self.status = "Finish drawing and resolve validation errors before publishing.".into();
            return;
        }
        self.request_id += 1;
        self.busy = true;
        self.review.publish_error = None;
        self.status = "Publishing…".into();
        let slug = self.slug.clone();
        let payload = self.editor.payload();
        cx.spawn(async move |this, cx| {
            let result = publish(slug, comment, payload).await;
            let _ = this.update(cx, |s, cx| {
                s.busy = false;
                match result {
                    Ok(diff) => {
                        s.editor.published(diff);
                        s.stash();
                        s.layers(cx);
                        s.review.clear_comment = true;
                        s.review.publish_error = None;
                        s.status = "Changes published".into();
                        s.panel = Panel::Inspect;
                        s.viewport(cx)
                    }
                    Err(e) => {
                        s.review.publish_error = Some(e.clone());
                        s.status = e;
                        s.stash();
                    }
                }
                cx.notify()
            });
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

pub(super) async fn load_layer(url: &str, slug: &str) -> Result<TileLayer, String> {
    let (config, base, _) = public_json::<catlas_map::WorldConfig>(url, Some(slug)).await?;
    let mut layer = config.into_layer().map_err(str::to_owned)?;
    let resolved =
        web_sys::Url::new_with_base(&layer.template, &base).map_err(|_| "Invalid tile URL")?;
    if !matches!(resolved.protocol().as_str(), "http:" | "https:") {
        return Err("Invalid tile protocol".into());
    }
    layer.template = resolved.href().replace("%7B", "{").replace("%7D", "}");
    Ok(layer)
}

impl Catlas {
    pub(super) fn unavailable(&mut self, error: String) {
        if self.resuming {
            view_url::clear(Some(&self.slug));
            let _ = browser().location().replace(&self.world_url(""));
        } else if self.slug.is_empty() {
            self.worlds.clear();
            self.home.load_error = Some(error);
        } else {
            self.status = error;
        }
    }

    pub(super) fn enter_offline(&mut self, cx: &mut Context<Self>) {
        if self.offline {
            return;
        }
        // A failed refresh must not discard work from a live editing session.
        if self.user.is_some()
            && (self.editor.dirty()
                || !self.editor.draft.is_empty()
                || self.busy
                || self.world_form.is_some())
        {
            self.status = "Connection lost. Reconnect to continue.".into();
            return;
        }
        self.offline = true;
        self.user = None;
        self.oidc = false;
        self.developer = false;
        self.load = None;
        self.pending_viewport = None;
        self.editor = Editor::default();
        self.layers(cx);
    }
}
