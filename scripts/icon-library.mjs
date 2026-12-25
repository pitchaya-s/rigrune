// Build the same catalog for Vite and the Node resolver tests.
import { readdirSync, readFileSync } from "node:fs";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { icons } from "lucide-react";
import * as simple from "simple-icons";

export const entries = [];
const artwork = [];
function add(source, slug, title, svg) {
  entries.push([source, slug, title]);
  artwork.push(svg);
}

for (const { slug, title, svg } of Object.values(simple))
  add("Simple Icons", slug, title, svg);

const dir = new URL(
  "./icons/",
  import.meta.resolve("@lobehub/icons-static-svg/package.json"),
);
for (const file of readdirSync(dir).sort()) {
  if (!file.endsWith(".svg")) continue;
  const svg = readFileSync(new URL(file, dir), "utf8");
  const slug = file.slice(0, -4);
  const [name, ...variants] = slug.split("-");
  const title = svg.match(/<title>([^<]+)<\/title>/)?.[1] ?? name;
  add("Lobe", slug, [title, ...variants].join(" "), svg);
}
/** The names on lucide.dev, with those it replaced, as [name, slug]. */
export const names = [];
for (const [name, icon] of Object.entries(icons)) {
  const title = name
    .replace(/([a-z0-9])([A-Z])/g, "$1 $2")
    .replace(/([a-zA-Z])(\d+)/g, "$1 $2");
  const slug = title.toLowerCase().replaceAll(" ", "-");
  const svg = renderToStaticMarkup(createElement(icon));
  add("Lucide", slug, title, svg);
  // An icon has all its names as classes.
  for (const [, other] of svg.matchAll(/\blucide-([a-z0-9-]+)/g))
    if (other !== slug) names.push([other, slug]);
}

export async function loadGlyph(index) {
  return artwork[index];
}

// Only ship names at startup. Each local module contains a page of SVGs.
export function iconLibrary() {
  const size = 64;
  const prefix = "virtual:rigrune-icons-";
  const pages = Array.from(
    { length: Math.ceil(entries.length / size) },
    (_, i) => prefix + i + ".js",
  );
  return {
    name: "rigrune-icons",
    resolveId(id) {
      if (id.startsWith(prefix)) return "\0" + id;
    },
    load(id) {
      if (id.endsWith("/scripts/icon-library.mjs")) {
        return `export const entries=${JSON.stringify(entries)};
          export const names=${JSON.stringify(names)};
          const pages=[${pages.map((page) => '()=>import("' + page + '")').join(",")}];
          export async function loadGlyph(i){
            const page=await pages[Math.floor(i/${size})]();
            return page.default[i%${size}];
          }`;
      }
      if (id.startsWith("\0" + prefix)) {
        const start = pages.indexOf(id.slice(1)) * size;
        return (
          "export default " + JSON.stringify(artwork.slice(start, start + size))
        );
      }
    },
  };
}
