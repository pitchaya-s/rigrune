import { iconLibrary } from "./scripts/icon-library.mjs";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [iconLibrary(), tailwindcss()],
  build: { license: { fileName: "licenses.md" } },
});
