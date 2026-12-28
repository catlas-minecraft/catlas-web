use super::*;
use serde::Deserialize;
use std::collections::HashSet;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StandaloneWorld {
    slug: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    config_url: String,
    #[serde(default)]
    bluemap_url: Option<String>,
    #[serde(default)]
    bluemap_map: Option<String>,
}

pub fn enabled() -> bool {
    js_sys::Reflect::get(&browser(), &"catlasStandalone".into())
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

async fn worlds() -> Result<(Vec<WorldEntry>, bool), String> {
    let (raw_list, base, offline) =
        api::public_json::<Vec<StandaloneWorld>>("./worlds.json", None).await?;
    let mut seen = HashSet::new();
    let mut list = Vec::with_capacity(raw_list.len());
    for world in raw_list {
        if !slug_ok(&world.slug) {
            return Err("Invalid slug".to_owned());
        }
        if !seen.insert(world.slug.clone()) {
            return Err(format!("Duplicate slug {}", world.slug));
        }
        let path = world.config_url.trim();
        if path.is_empty() {
            return Err(format!("Missing configUrl for {}", world.slug));
        }
        let url =
            web_sys::Url::new_with_base(path, &base).map_err(|_| "Invalid configUrl".to_owned())?;
        if !matches!(url.protocol().as_str(), "http:" | "https:") {
            return Err("Invalid configUrl protocol".into());
        }
        let bluemap_url = world
            .bluemap_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|s| web_sys::Url::new_with_base(s, &base).ok())
            .filter(|u| matches!(u.protocol().as_str(), "http:" | "https:"))
            .map(|u| u.href());
        list.push(WorldEntry {
            slug: world.slug,
            name: world.name,
            config_url: Some(url.href()),
            bluemap_url,
            bluemap_map: world.bluemap_map,
            created_by: None,
            creator_id: None,
            created_date: None,
        });
    }
    Ok((list, offline))
}

impl Catlas {
    pub(super) fn refresh_static(&mut self, cx: &mut Context<Self>) {
        self.home.loading = true;
        self.home.load_error = None;
        self.shared.status.clear();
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
                        if s.shared.slug.is_empty() {
                            s.shared.worlds = list;
                        } else if let Some(world) =
                            list.into_iter().find(|w| w.slug == s.shared.slug)
                        {
                            s.shared.worlds = vec![world];
                            s.fetch_layer(true, cx);
                        } else {
                            view_url::clear(Some(&s.shared.slug));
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
        if !self.shared.standalone {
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
