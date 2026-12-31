import { defineConfig } from "vite";

export default defineConfig({
  // Relative, because GitHub Pages serves the app from /Dogear/ and a site may from anywhere.
  base: "./",
  define: { __BUILD_ID__: JSON.stringify(Date.now().toString(36)) },
  // `host` so a phone on the same Wi-Fi can open the dev server.
  server: { host: true },
  preview: { host: true },
});
