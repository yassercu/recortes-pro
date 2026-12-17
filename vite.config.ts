import { defineConfig } from "vite";

/**
 * Multi-page setup: one HTML entry per Tauri window.
 * Root is `src/` so windows load as `toolbar.html`, `settings.html`, … both in
 * dev (http://localhost:1420/<page>.html) and in the bundled `dist/`.
 */
export default defineConfig({
  root: "src",
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: {
    outDir: "../dist",
    emptyOutDir: true,
    target: "chrome105",
    rollupOptions: {
      input: {
        toolbar: "src/toolbar.html",
        overlay: "src/overlay.html",
        thumb: "src/thumb.html",
        editor: "src/editor.html",
        pin: "src/pin.html",
        settings: "src/settings.html",
        welcome: "src/welcome.html",
        about: "src/about.html",
        recbar: "src/recbar.html",
      },
    },
  },
});
