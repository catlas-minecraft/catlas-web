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

async function tile(url: string, clientId: string, template: string, reload: boolean) {
  const client = await self.clients.get(clientId);
  if (!client) return download(url);
  const world = new URL(client.url).pathname.split("/")[2] || "world";
  // Keep this handle across the download. Deleting the named cache detaches
  // the handle, so an in-flight response cannot repopulate a cleared cache.
  const cache = await caches.open(`catlas-tiles-v1:${world}:${template}`).catch(() => null);
  if (!cache) return download(url);
  const saved = await cache.match(url).catch(() => null);
  if (!reload && saved && (saved.ok || Number(saved.headers.get("X-Catlas-Until")) > Date.now()))
    return saved;
  const response = await download(url, saved?.headers.get("ETag")).catch((error) => {
    if (saved?.ok) return saved;
    throw error;
  });
  if (saved?.ok && (response === saved || response.status === 304 || response.status >= 500))
    return saved;
  const missing = response.status === 404;
  if (
    !missing &&
    (response.status !== 200 || !response.headers.get("Content-Type")?.startsWith("image/"))
  )
    return response;
  if (/\b(private|no-store)\b/i.test(response.headers.get("Cache-Control") || "")) {
    await cache.delete(url).catch(() => false);
    return response;
  }
  const entry = missing
    ? new Response(null, {
        status: 404,
        headers: { "X-Catlas-Until": String(Date.now() + missingLifetime) },
      })
    : response;
  // Count missing tiles in settings without reading image bodies.
  const key = missing ? new Request(url, { headers: { "X-Catlas-Missing": "1" } }) : url;
  await cache.put(key, entry.clone()).catch(() => {});
  return entry;
}
