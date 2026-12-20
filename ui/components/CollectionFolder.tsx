import { Glyph } from "./resources/ResourceIcon";
import { iconById } from "./resources/icons";
import { cn } from "./ui";
import { Folder } from "lucide-react";
import type { Catalog } from "../lib/types";
import { colorOf } from "../lib/collectionColor";
import { isIconColor } from "./resources/iconColors";

export function CollectionFolder({
  name,
  catalog,
  className,
}: {
  name: string;
  catalog?: Catalog;
  className?: string;
}) {
  return (
    <CollectionGlyph
      name={name}
      icon={catalog?.folder_icons?.[name]}
      color={catalog?.folder_colors?.[name]}
      className={className}
    />
  );
}

export function CollectionGlyph({
  name,
  icon,
  color: override,
  className,
}: {
  name: string;
  icon?: string;
  color?: string;
  className?: string;
}) {
  const custom = isIconColor(override);
  const color = custom ? override : colorOf(name);
  const glyph = icon && iconById(icon);
  if (glyph)
    return (
      <span
        aria-hidden="true"
        data-collection-icon={glyph.id}
        className={cn(
          "inline-grid size-[17px] shrink-0 place-items-center [&>*]:size-full",
          className,
        )}
        style={{ color }}
      >
        <Glyph
          key={glyph.index}
          index={glyph.index}
          color={glyph.color && !custom}
        />
      </span>
    );
  return (
    <Folder
      aria-hidden="true"
      className={className}
      style={{ color }}
      fill={color + "33"}
    />
  );
}
