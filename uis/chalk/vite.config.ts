import { defineConfig } from "vite";

export default defineConfig({
  base: "./",
  build: { target: "chrome120", rollupOptions: { input: ["bar.html", "launcher.html", "widgets.html"] } },
  oxc: { jsx: { runtime: "automatic", importSource: "preact" } },
});
