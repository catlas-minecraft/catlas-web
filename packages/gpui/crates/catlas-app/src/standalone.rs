use super::*;
use std::collections::HashSet;

pub fn enabled() -> bool {
    js_sys::Reflect::get(&browser(), &"catlasStandalone".into())
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

async fn worlds() -> Result<(Vec<Value>, bool), String> {
    let (mut list, base, offline) = api::public_json::<Vec<Value>>("./worlds.json", None).await?;
    let mut seen = HashSet::new();
    for world in &mut list {
        let slug = world["slug"]
            .as_str()
            .filter(|s| slug_ok(s))
            .ok_or_else(|| "Invalid slug".to_owned())?;
        if !seen.insert(slug.to_owned()) {
            return Err(format!("Duplicate slug {slug}"));
        }
        let path = world["configUrl"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("Missing configUrl for {slug}"))?;
        let url =
            web_sys::Url::new_with_base(path, &base).map_err(|_| "Invalid configUrl".to_owned())?;
        if !matches!(url.protocol().as_str(), "http:" | "https:") {
            return Err("Invalid configUrl protocol".into());
        }
        world["configUrl"] = Value::String(url.href());
    }
    Ok((list, offline))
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
                    Ok((list, offline)) => {
                        if offline {
                            s.enter_offline(cx);
                        }
                        if s.slug.is_empty() {
                            s.worlds = list;
                        } else if let Some(world) = list.into_iter().find(|w| w["slug"] == s.slug) {
                            s.worlds = vec![world];
                            s.fetch_layer(true, cx);
                        } else {
                            view_url::clear(Some(&s.slug));
                            s.unavailable("Unknown world. Return to the world list.".into());
                        }
                    }
                    Err(e) => s.unavailable(format!("worlds.json: {e}")),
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
