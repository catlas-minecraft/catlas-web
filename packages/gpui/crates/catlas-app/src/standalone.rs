use super::*;
use std::collections::HashSet;

pub fn enabled() -> bool {
    js_sys::Reflect::get(&browser(), &"catlasStandalone".into())
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

async fn worlds() -> Result<Vec<Value>, String> {
    let response: web_sys::Response =
        wasm_bindgen_futures::JsFuture::from(browser().fetch_with_str("./worlds.json"))
            .await
            .map_err(|_| "Download failed")?
            .unchecked_into();
    if !response.ok() {
        return Err(format!("HTTP {}", response.status()));
    }
    let text = wasm_bindgen_futures::JsFuture::from(response.text().map_err(|_| "Missing body")?)
        .await
        .map_err(|_| "Read failed")?
        .as_string()
        .unwrap_or_default();
    let mut list: Vec<Value> = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let mut seen = HashSet::new();
    for world in &mut list {
        let slug = world["slug"]
            .as_str()
            .filter(|s| slug_ok(s))
            .ok_or("Invalid slug")?;
        if !seen.insert(slug.to_owned()) {
            return Err(format!("Duplicate slug {slug}"));
        }
        let path = world["configUrl"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("Missing configUrl for {slug}"))?;
        let url =
            web_sys::Url::new_with_base(path, &response.url()).map_err(|_| "Invalid configUrl")?;
        if !matches!(url.protocol().as_str(), "http:" | "https:") {
            return Err("Invalid configUrl protocol".into());
        }
        world["configUrl"] = Value::String(url.href());
    }
    Ok(list)
}

impl Catlas {
    pub(super) fn refresh_static(&mut self, cx: &mut Context<Self>) {
        self.home.loading = true;
        self.home.load_error = None;
        self.status.clear();
        self.request_id += 1;
        let id = self.request_id;
        self.config_generation += 1;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = worlds().await;
            let _ = this.update(cx, |s, cx| {
                if id != s.request_id {
                    return;
                }
                s.home.loading = false;
                match result {
                    Ok(list) if s.slug.is_empty() => s.worlds = list,
                    Ok(list) => {
                        if let Some(world) = list.into_iter().find(|w| w["slug"] == s.slug) {
                            s.worlds = vec![world];
                            s.fetch_layer(true, cx);
                        } else {
                            s.status = "Unknown world. Return to the world list.".into();
                        }
                    }
                    Err(e) => {
                        let error = format!("worlds.json: {e}");
                        if s.slug.is_empty() {
                            s.worlds.clear();
                            s.home.load_error = Some(error);
                        } else {
                            s.status = error;
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn world_url(&self, slug: &str) -> String {
        if !self.standalone {
            return if slug.is_empty() {
                "/".into()
            } else {
                format!("/worlds/{slug}")
            };
        }
        let url = page_url();
        url.set_hash("");
        if slug.is_empty() {
            url.search_params().delete("world");
        } else {
            url.search_params().set("world", slug);
        }
        url.href()
    }
}
