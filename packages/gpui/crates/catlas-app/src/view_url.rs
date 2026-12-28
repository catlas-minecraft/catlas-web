use super::*;
use std::time::Duration;

fn parse(hash: &str) -> Option<(Point, f64)> {
    let mut parts = hash.strip_prefix('#')?.split('/');
    let mut number = || parts.next()?.parse::<f64>().ok().filter(|n| n.is_finite());
    let zoom = number()?;
    let center = Point::new(number()?, number()?);
    parts.next().is_none().then_some((center, zoom))
}

pub fn read() -> (Point, f64) {
    parse(&page_url().hash()).unwrap_or((Point::default(), 17.))
}

pub fn listen(cx: &mut Context<Catlas>) {
    let entity = cx.weak_entity();
    let mut app = cx.to_async();
    let listener = Closure::<dyn FnMut()>::new(move || {
        let (center, zoom) = read();
        let _ = entity.update(&mut app, |this, cx| {
            this.shared
                .map
                .update(cx, |map, cx| map.set_view(center, zoom, cx));
            if this.shared.view_mode.is_bluemap() {
                let cam2d = this.shared.map.read(cx).camera;
                this.shared
                    .bluemap
                    .update(cx, |v, cx| v.sync_from_2d(cam2d, cx));
            }
        });
    });
    let _ =
        browser().add_event_listener_with_callback("hashchange", listener.as_ref().unchecked_ref());
    cx.on_release(move |_, _| {
        let _ = browser()
            .remove_event_listener_with_callback("hashchange", listener.as_ref().unchecked_ref());
    })
    .detach();
}

fn decimal(n: f64) -> String {
    let value = format!("{n:.2}");
    let trimmed = value.trim_end_matches('0').trim_end_matches('.');
    if trimmed == "-0" {
        "0".into()
    } else {
        trimmed.into()
    }
}

fn view_hash(camera: Camera) -> String {
    format!(
        "#{}/{}/{}",
        decimal(camera.zoom),
        decimal(camera.center.x),
        decimal(camera.center.y)
    )
}

impl Catlas {
    // Save the initial camera even if the page closes before the first debounced URL update.
    pub(super) fn remember_view(&self, cx: &Context<Self>) {
        remember(
            &self.shared.slug,
            &view_hash(self.shared.map.read(cx).camera),
        );
    }

    pub fn sync_view_url(&mut self, cx: &mut Context<Self>) {
        if self.shared.slug.is_empty() {
            return;
        }
        let camera = self.shared.camera;
        let delay = cx.background_executor().timer(Duration::from_millis(150));
        self.url_update = Some(cx.spawn(async move |this, cx| {
            delay.await;
            let hash = view_hash(camera);
            let _ = this.update(cx, |s, _| {
                if !s.shared.worlds.is_empty() && slug_ok(&s.shared.slug) {
                    remember(&s.shared.slug, &hash);
                }
            });
            let url = page_url();
            if url.hash() != hash
                && let Ok(history) = browser().history()
                && let Ok(state) = history.state()
            {
                url.set_hash(&hash);
                let _ = history.replace_state_with_url(&state, "", Some(&url.href()));
            }
        }));
    }
}

fn key() -> String {
    let scope = if standalone::enabled() {
        format!(
            "static:{}",
            page_url().pathname().trim_end_matches("index.html")
        )
    } else {
        "editor".to_owned()
    };
    format!("catlas:offline:v1:{scope}:view")
}

fn last_view() -> Option<(String, String)> {
    let raw = browser().local_storage().ok()??.get_item(&key()).ok()??;
    serde_json::from_str(&raw).ok()
}

fn remember(slug: &str, hash: &str) {
    if let (Ok(Some(store)), Ok(json)) = (
        browser().local_storage(),
        serde_json::to_string(&(slug, hash)),
    ) {
        let _ = store.set_item(&key(), &json);
    }
}

// A real navigation keeps the service worker's Client.url in sync with the map.
// Merely replacing history leaves the worker looking in the launch page's tile cache.
pub fn redirect_launch() -> bool {
    let url = page_url();
    if url.search() != "?launch=pwa"
        || !url.hash().is_empty()
        || (!standalone::enabled() && url.pathname() != "/")
    {
        return false;
    }
    let Some((slug, hash)) =
        last_view().filter(|(slug, hash)| slug_ok(slug) && parse(hash).is_some())
    else {
        url.set_search("");
        replace_history(&url);
        return false;
    };
    if standalone::enabled() {
        url.search_params().set("world", &slug);
    } else {
        url.set_pathname(&format!("/worlds/{slug}"));
    }
    url.set_hash(&hash);
    browser().location().replace(&url.href()).is_ok()
}

fn replace_history(url: &web_sys::Url) {
    if let Ok(history) = browser().history() {
        let _ = history.replace_state_with_url(&JsValue::NULL, "", Some(&url.href()));
    }
}

pub fn resume() -> bool {
    let url = page_url();
    if url.search_params().get("launch").as_deref() != Some("pwa") {
        return false;
    }
    url.search_params().delete("launch");
    replace_history(&url);
    true
}

pub fn clear(slug: Option<&str>) {
    if let Some((last, _)) = last_view()
        && slug.is_none_or(|s| s == last)
        && let Ok(Some(store)) = browser().local_storage()
    {
        let _ = store.remove_item(&key());
    }
}
