import { uploadBooks } from "./upload";
import { reader } from "./reader";

// Loads the wasm app, which owns everything once it runs, and says so if it can't.

declare const __BUILD_ID__: string;

type WasmModule = { default: (options: { module_or_path: string }) => Promise<unknown> };

async function boot(): Promise<void> {
  // Apply the saved appearance before loading the larger wasm module.
  let appearance: string | null = null;
  try { appearance = localStorage.getItem("dogear.theme"); } catch { /* storage disabled */ }
  if (appearance === "light" || appearance === "dark") {
    document.documentElement.style.colorScheme = appearance;
  }
  if (appearance === "light" || (appearance !== "dark" && !matchMedia("(prefers-color-scheme: dark)").matches)) {
    document.querySelector('meta[name="theme-color"]')?.setAttribute("content", "#faf9f5");
  }
  // For page.js, which is not part of this bundle.
  Object.assign(window, { dogearReader: reader, uploadBooks });
  // pkg/ files keep their names between builds, so the build id keeps a stale copy out.
  const at = (file: string) => new URL(`pkg/${file}?v=${__BUILD_ID__}`, document.baseURI).href;
  const app = (await import(/* @vite-ignore */ at("dogear_web.js"))) as WasmModule;
  await app.default({ module_or_path: at("dogear_web_bg.wasm") });
}

boot().catch((why: unknown) => {
  console.error("Dog Ear failed to start", why);
  const words = document.createElement("p");
  words.id = "failed";
  words.textContent = "Dog Ear couldn't start in this browser. It needs WebGL 2 or WebGPU.";
  document.getElementById("dogear-canvas")?.replaceWith(words);
});
