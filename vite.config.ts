import { iconLibrary } from "./scripts/icon-library.mjs";
import babel from "@rolldown/plugin-babel";
import tailwindcss from "@tailwindcss/vite";
import react, { reactCompilerPreset } from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [
    iconLibrary(),
    react(),
    // A component only draws again when something that it uses changed.
    babel({ presets: [reactCompilerPreset()] }),
    tailwindcss(),
  ],
  build: { license: { fileName: "licenses.md" } },
});
