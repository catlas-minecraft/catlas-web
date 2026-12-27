import { draft } from "./drafts";
import init from "./pkg/catlas_app.js";
Reflect.set(window, "catlasDraft", draft);

declare const __CATLAS_BUILD_INFO__: { commit: string; builtAt: string };

const status = document.getElementById("boot")!;
const fail = (error: unknown) => {
  status.textContent = "Unable to start Catlas. Check WebGPU or WebGL2 support. " + error;
  status.style.zIndex = "1";
};
window.addEventListener("contextmenu", (event) => event.preventDefault());
window.addEventListener("unhandledrejection", (event) => fail(event.reason), { once: true });
try {
  if (navigator.serviceWorker) {
    const swUrl = import.meta.env.DEV
      ? "/dev-sw.js?dev-sw"
      : import.meta.env.BASE_URL + "tile-worker.js";
    const ready = navigator.serviceWorker
      .register(swUrl, { type: "module" })
      .then(() => navigator.serviceWorker.ready)
      .catch(() => null);
    await Promise.race([ready, new Promise((resolve) => setTimeout(resolve, 3000))]);
  }
  Reflect.set(window, "catlasLicenses", import.meta.env.PROD);
  Reflect.set(window, "catlasStandalone", import.meta.env.MODE === "standalone");
  Reflect.set(window, "catlasBuildInfo", __CATLAS_BUILD_INFO__);
  await init();
  status.textContent = "";
} catch (error) {
  fail(error);
}
