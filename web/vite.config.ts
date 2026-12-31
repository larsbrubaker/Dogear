import { defineConfig } from "vite";

export default defineConfig({
  // Relative, because GitHub Pages serves the app from /Dogear/ and a site may from anywhere.
  base: "./",
  define: {
    __VOICE_PARTS__: JSON.stringify(["model.gguf.0", "model.gguf.1", "model.gguf.2"]),
    __BUILD_ID__: JSON.stringify(Date.now().toString(36)),
  },
  // Its worker and wasm are found beside its own files.
  optimizeDeps: { exclude: ["phonon-tts"] },
  worker: { format: "es" },
  // `host` so a phone on the same Wi-Fi can open the dev server.
  server: { host: true },
  preview: { host: true },
});
