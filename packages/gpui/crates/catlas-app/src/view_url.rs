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
            this.map
                .update(cx, |map, cx| map.set_view(center, zoom, cx));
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

impl Catlas {
    pub fn sync_view_url(&mut self, cx: &mut Context<Self>) {
        if self.slug.is_empty() || self.sample {
            return;
        }
        let camera = self.camera;
        let delay = cx.background_executor().timer(Duration::from_millis(150));
        self.url_update = Some(cx.spawn(async move |_, _| {
            delay.await;
            let hash = format!(
                "#{}/{}/{}",
                decimal(camera.zoom),
                decimal(camera.center.x),
                decimal(camera.center.y)
            );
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
