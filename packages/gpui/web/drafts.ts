// The payload is opaque Rust JSON. Parsing it in JS would round 64-bit entity IDs.
type Draft = {
  id: string;
  revision: number;
  time: number;
  summary: string;
  payload: string;
};
function newId() {
  // crypto.randomUUID is unavailable on local HTTP development servers.
  return Array.from(crypto.getRandomValues(new Uint8Array(16)), (n) =>
    n.toString(16).padStart(2, "0"),
  ).join("");
}
const prefix = "catlas:recovery:";
let active = "";
let revision = 0;
let release: (() => void) | undefined;
let pending: Draft | undefined;
let queue = Promise.resolve();

function open() {
  return new Promise<IDBDatabase>((resolve, reject) => {
    const request = indexedDB.open("catlas-drafts", 1);
    request.onupgradeneeded = () => request.result.createObjectStore("drafts", { keyPath: "id" });
    request.onerror = () => reject(request.error);
    request.onsuccess = () => resolve(request.result);
  });
}

async function transaction<T>(run: (store: IDBObjectStore, finish: (value: T) => void) => void) {
  const db = await open();
  try {
    return await new Promise<T>((resolve, reject) => {
      const tx = db.transaction("drafts", "readwrite");
      let result: T;
      tx.oncomplete = () => resolve(result);
      tx.onabort = () => reject(tx.error ?? new Error("Draft changed in another tab"));
      run(tx.objectStore("drafts"), (value) => {
        result = value;
      });
    });
  } finally {
    db.close();
  }
}

async function acquire(id: string) {
  if (!navigator.locks) return;
  await new Promise<void>((resolve, reject) => {
    void navigator.locks
      .request(id, { ifAvailable: true }, async (lock) => {
        if (!lock) return reject(new Error("Draft in use"));
        await new Promise<void>((done) => {
          release = done;
          resolve();
        });
      })
      .catch(reject);
  });
}

function close() {
  release?.();
  release = undefined;
  active = "";
  revision = 0;
  pending = undefined;
}

function clearBackup(id: string) {
  try {
    localStorage.removeItem(prefix + id);
  } catch {
    /* Optional recovery storage. */
  }
}

function backup() {
  if (pending) {
    try {
      localStorage.setItem(prefix + pending.id, JSON.stringify(pending));
    } catch {
      /* Keep the last successful save. */
    }
  }
}
document.addEventListener("visibilitychange", () => {
  if (document.hidden) backup();
});
// Run after the editor captures any still-debounced edits on pagehide.
window.addEventListener("pagehide", () => queueMicrotask(backup));

async function list(scope: string) {
  const held = new Set((await navigator.locks?.query())?.held?.map((l) => l.name));
  const recoveries: Draft[] = [];
  try {
    for (const key of Object.keys(localStorage)) {
      if (!key.startsWith(prefix + scope)) continue;
      const id = key.slice(prefix.length);
      if (held.has(id)) continue;
      const row = JSON.parse(localStorage.getItem(key)!) as Draft;
      if (row?.id === id && typeof row.payload === "string") recoveries.push(row);
    }
  } catch {
    /* IndexedDB can still be available. */
  }
  const legacyKey = scope.slice(0, -1);
  let legacy: string | null = null;
  try {
    legacy = sessionStorage.getItem(legacyKey);
  } catch {
    /* Optional migration. */
  }
  const rows = await transaction<Draft[]>((store, done) => {
    if (legacy)
      store.put({
        id: scope + newId(),
        revision: 1,
        time: 0,
        summary: "Previous session",
        payload: legacy,
      });
    for (const row of recoveries) {
      const get = store.get(row.id);
      get.onsuccess = () => {
        const old = get.result as Draft | undefined;
        if (!old || old.revision < row.revision) store.put(row);
      };
    }
    const read = () => {
      const request = store.getAll(IDBKeyRange.bound(scope, scope + "\uffff"));
      request.onsuccess = () => done(request.result as Draft[]);
    };
    // Queue the list after the conditional recovery writes.
    const barrier = store.count();
    barrier.onsuccess = read;
  });
  for (const row of recoveries) clearBackup(row.id);
  if (legacy) sessionStorage.removeItem(legacyKey);
  return JSON.stringify(
    rows
      .sort((a, b) => b.time - a.time)
      .map((r) => ({
        id: r.id,
        revision: r.revision,
        summary: r.summary,
        locked: held.has(r.id),
        date: r.time ? new Date(r.time).toLocaleString() : "Unknown save time",
      })),
  );
}

async function run(action: string, key: string, value: string, row: Draft | null) {
  if (action === "list") return list(key);
  if (action === "close") {
    close();
    return "";
  }
  if (action === "restore" || action === "discard") {
    await acquire(key);
    try {
      const row = await transaction<Draft>((store, done) => {
        const get = store.get(key);
        get.onsuccess = () => {
          const old = get.result as Draft | undefined;
          if (old?.revision !== Number(value)) return store.transaction.abort();
          if (action === "discard") store.delete(key);
          done(old);
        };
      });
      if (action === "restore") {
        active = key;
        revision = row.revision;
        return row.payload;
      }
      clearBackup(key);
    } finally {
      if (!active) close();
    }
    return "";
  }
  if (action !== "remove" && action !== "save") throw new Error("Unknown draft action");
  if (action === "remove" && !active) return "";
  if (!active && row) {
    await acquire(row.id);
    active = row.id;
  }
  await transaction<void>((store, done) => {
    const get = store.get(active);
    get.onsuccess = () => {
      const old = get.result as Draft | undefined;
      if ((old?.revision ?? 0) !== revision) return store.transaction.abort();
      if (row) store.put(row);
      else store.delete(active);
      done();
    };
  });
  if (row) {
    revision = row.revision;
    if (pending?.revision === revision) pending = undefined;
  } else {
    clearBackup(active);
    close();
  }
  if (!pending && active) clearBackup(active);
  return "";
}

export function draft(action: string, key: string, value: string, summary: string) {
  if (action === "save") {
    pending = {
      id: pending?.id || active || key + newId(),
      revision: (pending?.revision ?? revision) + 1,
      time: Date.now(),
      summary,
      payload: value,
    };
    if (document.hidden) backup();
  }
  const row = action === "save" ? pending! : null;
  const result = queue.then(() => run(action, key, value, row));
  queue = result.then(
    () => {},
    () => {
      backup();
    },
  );
  return result;
}
