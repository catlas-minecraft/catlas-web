use std::collections::HashMap;

const MISSING_LIFETIME_MS: f64 = 900_000.;
const MAX_DEADLINE_MS: f64 = 9_007_199_254_740_991.;

#[derive(Clone, Copy, Debug, Default)]
pub struct CacheHeaders<'a> {
    pub cache_control: Option<&'a str>,
    /// `None` if the `Expires` header is absent, `Some(None)` if present but unparseable,
    /// and `Some(Some(ms))` if parsed to a finite Unix timestamp in milliseconds.
    pub expires_ms: Option<Option<f64>>,
    pub date_ms: Option<f64>,
    pub age: Option<&'a str>,
}

fn split_directives(control: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut start = 0;
    let mut in_quotes = false;
    let mut escaped = false;
    for (i, ch) in control.char_indices() {
        if in_quotes {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_quotes = false;
            }
        } else if ch == '"' {
            in_quotes = true;
        } else if ch == ',' {
            let part = control[start..i].trim();
            if !part.is_empty() {
                out.push(part);
            }
            start = i + 1;
        }
    }
    let tail = control[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

fn parse_policy(control: &str) -> HashMap<String, String> {
    let mut directives: HashMap<String, String> = HashMap::new();
    for item in split_directives(control) {
        let (key, value) = match item.split_once('=') {
            Some((k, v)) => (k.trim(), v.trim()),
            None => (item.trim(), ""),
        };
        let name = key.to_ascii_lowercase();
        if name.is_empty() {
            continue;
        }
        let unquoted = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .unwrap_or(value);
        directives
            .entry(name)
            .and_modify(|existing| existing.clear())
            .or_insert_with(|| unquoted.to_owned());
    }
    directives
}

/// Computes the tile freshness deadline (Unix epoch ms) matching `tile-worker.ts`.
pub fn cache_deadline(headers: CacheHeaders<'_>, status: u16, started: f64, now: f64) -> f64 {
    let rules = parse_policy(headers.cache_control.unwrap_or(""));
    if rules.contains_key("no-cache")
        || rules.contains_key("private")
        || rules.contains_key("no-store")
    {
        return 0.;
    }
    let origin_time = headers.date_ms.filter(|v| v.is_finite()).unwrap_or(now);
    let lifetime = if let Some(max_age) = rules.get("max-age") {
        if max_age.is_empty() || !max_age.bytes().all(|b| b.is_ascii_digit()) {
            return 0.;
        }
        let Ok(seconds) = max_age.parse::<f64>() else {
            return 0.;
        };
        if !seconds.is_finite() {
            return 0.;
        }
        seconds * 1000.
    } else if let Some(expires) = headers.expires_ms {
        let Some(expires_ms) = expires.filter(|v| v.is_finite()) else {
            return 0.;
        };
        let delta = expires_ms - origin_time;
        if !delta.is_finite() {
            return 0.;
        }
        delta
    } else {
        return if status == 404 {
            now + MISSING_LIFETIME_MS
        } else {
            f64::INFINITY
        };
    };
    // RFC 9111 §4.2.3: Age includes time spent in upstream caches.
    let age_ms = headers
        .age
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .map(|v| v.max(0.) * 1000.)
        .unwrap_or(0.);
    let corrected_age = (now - origin_time).max(age_ms + now - started);
    (now + lifetime - corrected_age).clamp(0., MAX_DEADLINE_MS)
}
