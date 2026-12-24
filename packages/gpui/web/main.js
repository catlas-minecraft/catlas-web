import init from "./pkg/catlas_app.js";

const status = document.getElementById("boot");
const fail = (error) => {
  status.textContent = "Unable to start Catlas. Check WebGPU or WebGL2 support. " + error;
  status.style.zIndex = 1;
};
window.addEventListener("contextmenu", (event) => event.preventDefault());
window.addEventListener("unhandledrejection", (event) => fail(event.reason), { once: true });
try {
  await init();
  status.textContent = "";
} catch (error) {
  fail(error);
}
