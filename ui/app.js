const platform = document.querySelector("#platform");
async function load() {
  try {
    const invoke = window.__TAURI__?.core?.invoke;
    if (!invoke) throw new Error("browser preview");
    const info = await invoke("app_info");
    platform.textContent = info.platform;
    document.querySelector("#version").textContent = info.version;
  } catch { platform.textContent = navigator.platform || "web preview"; }
}
load();
