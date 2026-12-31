// Loads the wasm app, which owns everything once it runs, and says so if it can't.

declare const __BUILD_ID__: string;

type WasmModule = { default: (options: { module_or_path: string }) => Promise<unknown> };

async function boot(): Promise<void> {
  // pkg/ files keep their names between builds, so the build id keeps a stale copy out.
  const at = (file: string) => new URL(`pkg/${file}?v=${__BUILD_ID__}`, document.baseURI).href;
  const app = (await import(/* @vite-ignore */ at("dogear_web.js"))) as WasmModule;
  await app.default({ module_or_path: at("dogear_web_bg.wasm") });
}

boot().catch((why: unknown) => {
  console.error("Dogear failed to start", why);
  const words = document.createElement("p");
  words.id = "failed";
  words.textContent = "Dogear couldn't start in this browser. It needs WebGL 2 or WebGPU.";
  document.getElementById("dogear-canvas")?.replaceWith(words);
});
