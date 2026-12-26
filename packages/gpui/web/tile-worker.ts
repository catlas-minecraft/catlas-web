declare const self: ServiceWorkerGlobalScope;
const tileAccept = /^image\/\*, application\/x-catlas-([a-f0-9]{64})(-reload)?;q=0$/;
const missingLifetime = 15 * 60 * 1000;

self.addEventListener("activate", (event) => event.waitUntil(self.clients.claim()));

self.addEventListener("fetch", (event) => {
  const { request, clientId } = event;
  if (request.method !== "GET" || request.credentials !== "omit" || !clientId) return;
  const match = tileAccept.exec(request.headers.get("Accept") || "");
  if (match) event.respondWith(tile(request.url, clientId, match[1], !!match[2]));
});

async function download(url: string, tag?: string | null) {
  const options: RequestInit = { credentials: "omit", cache: "no-store" };
  if (!tag) return fetch(url, options);
  try {
    return await fetch(url, { ...options, headers: { "If-None-Match": tag } });
  } catch (error) {
    // A third-party server may expose ETag but reject the conditional preflight.
    if (new URL(url).origin === self.location.origin) throw error;
    return fetch(url, options);
  }
}

const deadline = "X-Catlas-Until";

function policy(headers: Headers) {
  const control = headers.get("Cache-Control") ?? "";
  // Quoted field lists can contain commas.
  const directives = new Map<string, string>();
  for (const item of control.match(/(?:[^,"]|"[^"]*")+/g) ?? []) {
    const [key, value = ""] = item.trim().split("=", 2);
    const name = key.trim().toLowerCase();
    directives.set(name, directives.has(name) ? "" : value.trim().replace(/^"(.*)"$/, "$1"));
  }
  return directives;
}

function expiresAt(headers: Headers, status: number, started: number, now: number) {
  const rules = policy(headers);
  if (rules.has("no-cache") || rules.has("private") || rules.has("no-store")) return 0;
  const date = Date.parse(headers.get("Date") ?? "");
  const originTime = Number.isFinite(date) ? date : now;
  const maxAge = rules.get("max-age");
  let lifetime: number;
  if (maxAge !== undefined) {
    if (!/^\d+$/.test(maxAge)) return 0;
    lifetime = Number(maxAge) * 1000;
  } else if (headers.has("Expires")) {
    lifetime = Date.parse(headers.get("Expires")!) - originTime;
    if (!Number.isFinite(lifetime)) return 0;
  } else {
    return status === 404 ? now + missingLifetime : Number.MAX_SAFE_INTEGER;
  }
  // RFC 9111 §4.2.3: Age includes time spent in upstream caches.
  const age = Number(headers.get("Age"));
  const correctedAge = Math.max(
    now - originTime,
    (Number.isFinite(age) ? Math.max(0, age) * 1000 : 0) + now - started,
  );
  return Math.max(0, Math.min(Number.MAX_SAFE_INTEGER, now + lifetime - correctedAge));
}

async function tile(url: string, clientId: string, template: string, reload: boolean) {
  const client = await self.clients.get(clientId);
  const clientUrl = client && new URL(client.url);
  const world =
    clientUrl &&
    (import.meta.env.MODE === "standalone"
      ? clientUrl.searchParams.get("world")
      : clientUrl.pathname.split("/")[2] || "world");
  // Keep the handle across the download so deletion detaches in-flight writes.
  const cache = world
    ? await caches.open(`catlas-tiles-v1:${world}:${template}`).catch(() => null)
    : null;
  const saved = await cache?.match(url).catch(() => null);
  const started = Date.now();
  const fresh = saved && Number(saved.headers.get(deadline)) > started;
  if (!reload && fresh) return saved;

  const previous = saved && policy(saved.headers);
  const fallback =
    saved?.ok && !previous?.has("no-cache") && (fresh || !previous?.has("must-revalidate"));
  const response = await download(url, saved?.headers.get("ETag")).catch((error) => {
    if (fallback) return saved;
    throw error;
  });
  if (response === saved || (fallback && response.status >= 500)) return saved;
  const validated = response.status === 304 && saved;
  const source = validated || response;
  const missing = source.status === 404;
  if (
    !missing &&
    (source.status !== 200 || !source.headers.get("Content-Type")?.startsWith("image/"))
  )
    return response;

  // Merge only validation metadata. Age and Date refer to this exchange.
  const headers = new Headers(source.headers);
  if (validated) {
    headers.delete("age");
    headers.delete("date");
    for (const key of [
      "cache-control",
      "expires",
      "date",
      "age",
      "etag",
      "last-modified",
      "vary",
    ]) {
      const value = response.headers.get(key);
      if (value !== null) headers.set(key, value);
    }
  }
  const rules = policy(headers);
  headers.set(deadline, String(expiresAt(headers, source.status, started, Date.now())));
  // The Fetch body is already decoded, and 404 bodies are discarded.
  headers.delete("Content-Encoding");
  headers.delete("Content-Length");
  const entry = new Response(missing ? null : source.body, { status: source.status, headers });
  if (cache) {
    if (rules.has("private") || rules.has("no-store") || headers.get("Vary") === "*") {
      await cache.delete(url).catch(() => false);
    } else {
      const key = missing ? new Request(url, { headers: { "X-Catlas-Missing": "1" } }) : url;
      await cache.put(key, entry.clone()).catch(() => {});
    }
  }
  return entry;
}
