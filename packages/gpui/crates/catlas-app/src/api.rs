use super::*;
use catlas_core::{UploadResult, Viewport};
use std::time::Duration;
use wasm_bindgen_futures::JsFuture;

fn message(e: JsValue) -> String {
    format!("Network error: {e:?}")
}
async fn request(method: &str, path: &str, body: Option<Value>) -> Result<String, String> {
    let init = web_sys::RequestInit::new();
    init.set_method(method);
    if let Some(payload) = body {
        let headers = js_sys::Object::new();
        js_sys::Reflect::set(&headers, &"Content-Type".into(), &"application/json".into())
            .map_err(message)?;
        init.set_headers(&headers);
        init.set_body(&payload.to_string().into());
    }
    let response: web_sys::Response =
        JsFuture::from(browser().fetch_with_str_and_init(&format!("/api/{path}"), &init))
            .await
            .map_err(message)?
            .dyn_into()
            .map_err(message)?;
    let text = JsFuture::from(response.text().map_err(message)?)
        .await
        .map_err(message)?
        .as_string()
        .unwrap_or_default();
    if !response.ok() {
        if response.status() == 502 && path.contains("/viewport?") {
            return Err("World data API unavailable (502). Map tiles load separately.".into());
        }
        return Err(format!(
            "{} {}: {}",
            response.status(),
            path,
            text.chars().take(160).collect::<String>()
        ));
    }
    Ok(text)
}
async fn json_request(method: &str, path: &str, body: Option<Value>) -> Result<Value, String> {
    let text = request(method, path, body).await?;
    serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))
}
async fn get(path: &str) -> Result<Value, String> {
    json_request("GET", path, None).await
}
async fn publish(slug: String, comment: String, payload: Value) -> Result<UploadResult, String> {
    if get("auth/session").await?["user"].is_null() {
        return Err("Sign in before publishing.".into());
    }
    let collection = format!("worlds/{slug}/changesets");
    let created = json_request("POST", &collection, Some(json!({"comment":comment}))).await?;
    let id = created["id"].as_i64().ok_or("Missing changeset ID")?;
    let path = format!("{collection}/{id}");
    let result = async {
        let body = request("POST", &format!("{path}/upload"), Some(payload)).await?;
        let diff: UploadResult = serde_json::from_str(&body).map_err(|e| e.to_string())?;
        request("POST", &format!("{path}/publish"), None).await?;
        Ok(diff)
    }
    .await;
    if result.is_err() {
        let _ = request("POST", &format!("{path}/abandon"), None).await;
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
        if self.standalone {
            return self.refresh_static(cx);
        }
        let slug = self.slug.clone();
        if slug.is_empty() {
            self.home.loading = true;
            self.home.load_error = None;
            cx.notify();
        }
        cx.spawn(async move |this, cx| {
            let config = get("auth/config").await.unwrap_or_default();
            let session = get("auth/session").await.unwrap_or_default();
            let _ = this.update(cx, |s, cx| {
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
        cx.spawn(async move |this, cx| {
            let response = get(&format!(
                "worlds{}",
                if slug.is_empty() {
                    String::new()
                } else {
                    format!("/{slug}")
                }
            ))
            .await;
            let _ = this.update(cx, |s, cx| {
                if slug.is_empty() {
                    s.home.loading = false;
                }
                match response {
                    Ok(data) => {
                        s.worlds = data.as_array().cloned().unwrap_or_else(|| vec![data]);
                        if slug.is_empty() {
                            s.home.load_error = None;
                        } else {
                            s.refresh_tile_layer(cx);
                        }
                    }
                    Err(e) => {
                        if slug.is_empty() {
                            s.home.load_error = Some(e);
                        } else {
                            s.status = e;
                        }
                    }
                }
                cx.notify()
            });
        })
        .detach()
    }
    pub fn viewport(&mut self, cx: &mut Context<Self>) {
        if self.standalone
            || self.sample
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
            let data = request("GET", &url, None)
                .await
                .and_then(|v| serde_json::from_str::<Viewport>(&v).map_err(|e| e.to_string()));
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
        if self.standalone || self.sample || self.slug.is_empty() {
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
                if logout { "DELETE" } else { "POST" },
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
            let result = request("POST", "worlds", Some(body)).await;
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

pub(super) async fn load_layer(url: &str) -> Result<TileLayer, String> {
    let response: web_sys::Response = JsFuture::from(browser().fetch_with_str(url))
        .await
        .map_err(message)?
        .dyn_into()
        .map_err(message)?;
    if !response.ok() {
        return Err(format!("HTTP {}", response.status()));
    }
    let text = JsFuture::from(response.text().map_err(message)?)
        .await
        .map_err(message)?
        .as_string()
        .ok_or("Missing JSON")?;
    let config: catlas_map::WorldConfig = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let mut layer = config.into_layer().map_err(str::to_owned)?;
    let resolved =
        web_sys::Url::new_with_base(&layer.template, &response.url()).map_err(message)?;
    if !matches!(resolved.protocol().as_str(), "http:" | "https:") {
        return Err("Invalid tile protocol".into());
    }
    layer.template = resolved.href().replace("%7B", "{").replace("%7D", "}");
    Ok(layer)
}
