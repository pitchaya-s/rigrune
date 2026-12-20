import { type CSSProperties, useEffect, useState } from "react";
import { loadGlyph } from "../../../scripts/icon-library.mjs";
import { cn } from "../ui";
import { resolveIcon } from "./icons";
import { Blocks } from "lucide-react";
import { usePreferences } from "../../settings/preferences";
import { isIconColor, palette, typeStyles, type Kind } from "./iconColors";

import type { Catalog, Resource } from "../../lib/types";

const assets = new Map<number, Promise<string>>();
function imageUrl(index: number) {
  let asset = assets.get(index);
  if (!asset) {
    asset = loadGlyph(index).then(
      (svg) => "data:image/svg+xml," + encodeURIComponent(svg),
    );
    assets.set(index, asset);
  }
  return asset;
}
export function Glyph({ index, color }: { index: number; color: boolean }) {
  const [url, setUrl] = useState<string>();
  useEffect(() => {
    let active = true;
    imageUrl(index)
      .then((src) => {
        if (active) setUrl(src);
      })
      .catch(() => assets.delete(index));
    return () => {
      active = false;
    };
  }, [index]);
  if (!url) return <Blocks />;
  if (color)
    return (
      <img src={url} alt="" draggable={false} className="object-contain" />
    );
  const mask = 'url("' + url + '")';
  return (
    <span
      className="bg-current [-webkit-mask:center/contain_no-repeat] [mask:center/contain_no-repeat]"
      style={{ maskImage: mask, WebkitMaskImage: mask }}
    />
  );
}

// Icons are bare glyphs in their colour. Only near-white and near-black
// custom colours get a contrasting backing so they stay visible.
function tile(color: string): CSSProperties {
  if (Object.values(palette).includes(color)) {
    return { "--icon-tint": color } as CSSProperties;
  }
  const channels = [1, 3, 5]
    .map((i) => parseInt(color.slice(i, i + 2), 16) / 255)
    .map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  const lightness =
    0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2];
  if (lightness >= 0.15 && lightness <= 0.22) return { color };
  const base =
    lightness > 0.22
      ? "#1c2321"
      : lightness < 0.15
        ? "white"
        : "var(--surface)";
  return {
    color,
    backgroundColor: `color-mix(in srgb, ${color} 12%, ${base})`,
  };
}

export function ResourceIcon({
  icon,
  kind,
  color,
  className,
}: {
  kind?: Kind;
  icon: ReturnType<typeof resolveIcon>;
  color?: string;
  className?: string;
}) {
  const [defaults] = usePreferences().iconColors;
  const tint = kind && (isIconColor(color) ? color : defaults[kind]);
  return (
    <span
      style={tint ? tile(tint) : undefined}
      data-icon-color={tint}
      aria-hidden="true"
      data-resource-icon={icon.id}
      className={cn(
        "inline-grid size-8 flex-none place-items-center rounded-lg [&>*]:size-[60%]",
        tint
          ? "text-[color:var(--icon-tint)] dark:text-[color:color-mix(in_srgb,var(--icon-tint)_48%,white)]"
          : kind
            ? glyphStyles[kind]
            : "text-muted",
        className,
      )}
    >
      <Glyph
        key={icon.index}
        index={icon.index}
        color={!!kind && icon.color && !tint}
      />
    </span>
  );
}

// The type colour without the tile behind it.
const glyphStyles = Object.fromEntries(
  Object.entries(typeStyles).map(([kind, classes]) => [
    kind,
    classes
      .split(" ")
      .filter((c) => !/(^|:)bg-/.test(c))
      .join(" "),
  ]),
) as Record<Kind, string>;

export function MemberIcon({
  item,
  catalog,
}: {
  item?: Resource;
  catalog: Catalog;
}) {
  return item ? (
    <ResourceIcon
      kind={item.kind}
      icon={resolveIcon(item, catalog)}
      color={catalog.labels[item.id]?.icon_color}
      className="size-6 rounded-md"
    />
  ) : null;
}
