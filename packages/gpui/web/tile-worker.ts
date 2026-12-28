import {
  cleanupOutdatedCaches,
  createHandlerBoundToURL,
  precacheAndRoute,
} from "workbox-precaching";
import { NetworkFirst } from "workbox-strategies";
import { registerRoute } from "workbox-routing";

declare const self: ServiceWorkerGlobalScope & {
  __WB_MANIFEST: Parameters<typeof precacheAndRoute>[0];
};

if (import.meta.env.PROD) {
  cleanupOutdatedCaches();
  precacheAndRoute(self.__WB_MANIFEST);
  const scope = new URL(self.registration.scope);
  registerRoute(({ request, url }) => {
    if (
      request.mode !== "navigate" ||
      url.origin !== scope.origin ||
      !url.pathname.startsWith(scope.pathname)
    )
      return false;
    const path = url.pathname.slice(scope.pathname.length);
    return (
      path === "" ||
      path === "index.html" ||
      (import.meta.env.MODE !== "standalone" && /^worlds\/[a-z0-9-]+$/.test(path))
    );
  }, createHandlerBoundToURL("index.html"));
}

const tileAccept = /^image\/\*, application\/x-catlas-([a-f0-9]{64})(-reload)?;q=0$/;
const missingLifetime = 15 * 60 * 1000;

self.addEventListener("activate", (event) => event.waitUntil(self.clients.claim()));

self.addEventListener("fetch", (event) => {
  const { request, clientId } = event;
  if (request.method !== "GET" || request.credentials !== "omit" || !clientId) return;
  const match = tileAccept.exec(request.headers.get("Accept") || "");
  if (match) return event.respondWith(tile(request.url, clientId, match[1], !!match[2]));
  if (import.meta.env.PROD) {
    const data = publicData(event);
    if (data) event.respondWith(data);
  }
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

const standalone = import.meta.env.MODE === "standalone";
const publicPrefix = `catlas-public-v1:${import.meta.env.MODE}:${self.registration.scope}:`;
const listUrl = new URL(standalone ? "worlds.json" : "/api/worlds", self.registration.scope).href;
const configAccept = /^application\/json, application\/x-catlas-config-([a-z0-9-]{1,64});q=0$/;

function publicData(event: FetchEvent) {
  const { request } = event;
  const url = new URL(request.url);
  const config = configAccept.exec(request.headers.get("Accept") ?? "")?.[1];
  const detail =
    !standalone && url.origin === self.location.origin && !url.search
      ? /^\/api\/worlds\/([a-z0-9-]{1,64})$/.exec(url.pathname)?.[1]
      : undefined;
  if (
    config
      ? url.origin === self.location.origin && url.pathname.startsWith("/api/")
      : !detail && request.url !== listUrl
  )
    return;
  const cacheName = publicPrefix + (config ?? detail ?? "");
  const strategy = new NetworkFirst({
    cacheName,
    plugins: [
      {
        async cacheWillUpdate({ response }) {
          const rules = policy(response.headers);
          if (
            response.status === 200 &&
            response.headers.get("Vary") !== "*" &&
            !["no-store", "private", "no-cache", "must-revalidate"].some((key) => rules.has(key))
          ) {
            const data = await response
              .clone()
              .json()
              .catch(() => null);
            if (
              config
                ? typeof data?.tiles?.path === "string" || typeof data?.bluemap?.url === "string"
                : detail
                  ? data?.slug === detail
                  : Array.isArray(data)
            )
              return response;
          }
          if (response.status < 500) await (await caches.open(cacheName)).delete(request);
          return null;
        },
        async cachedResponseWillBeUsed({ cachedResponse }) {
          // Keep the original response URL for resolving relative tile paths after redirects.
          if (config) return cachedResponse;
          return offlineWorlds(cachedResponse, detail);
        },
      },
    ],
  });
  return strategy.handle({ event, request });
}

interface World {
  slug: string;
  configUrl?: string;
}

async function offlineWorlds(saved: Response | undefined, detail?: string) {
  const names = await caches.keys();
  const worlds: World[] = [];
  if (detail || standalone) {
    if (saved) {
      const data = await saved.json();
      if (detail) worlds.push(data);
      else
        for (const world of data) {
          if (world?.configUrl)
            worlds.push({ ...world, configUrl: new URL(world.configUrl, saved.url).href });
        }
    }
  } else {
    // A direct link may have cached a detail without ever loading the index.
    for (const cacheName of names) {
      if (!cacheName.startsWith(publicPrefix) || cacheName === publicPrefix) continue;
      const slug = cacheName.slice(publicPrefix.length);
      const world = await caches.match(listUrl + "/" + slug, { cacheName });
      if (world) worlds.push(await world.json());
    }
  }
  const available = [];
  for (const world of worlds) {
    if (await hasTiles(world, names).catch(() => false)) available.push(world);
  }
  const headers = { "X-Catlas-Offline": "1" };
  return available.length
    ? Response.json(detail ? available[0] : available, { headers })
    : new Response(null, { status: 503, headers });
}

async function hasTiles({ slug, configUrl }: World, names: string[]) {
  if (!configUrl) return false;
  const request = new Request(new URL(configUrl, self.location.origin), {
    headers: { Accept: `application/json, application/x-catlas-config-${slug};q=0` },
  });
  const config = await caches.match(request, { cacheName: publicPrefix + slug });
  if (!config) return false;
  // Match catlas_map::template_id, including URL resolution against the final config URL.
  const path = (await config.json())?.tiles?.path;
  if (typeof path !== "string") return false;
  const template = new URL(path, config.url).href.replaceAll("%7B", "{").replaceAll("%7D", "}");
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(template));
  const id = Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, "0")).join("");
  const key = `catlas-tiles-v1:${slug}:${id}`;
  if (!names.includes(key)) return false;
  const tiles = await (await caches.open(key)).keys();
  return tiles.some((tile) => !tile.headers.has("X-Catlas-Missing"));
}
