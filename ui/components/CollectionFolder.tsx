import { Folder } from "lucide-react";
import type { Catalog } from "../lib/types";
import { colorOf } from "../lib/collectionColor";
import { isIconColor } from "./resources/iconColors";

export function CollectionFolder({
  name,
  catalog,
  preview,
  className,
}: {
  name: string;
  catalog?: Catalog;
  preview?: string;
  className?: string;
}) {
  const override = preview ?? catalog?.folder_colors?.[name];
  const color = isIconColor(override) ? override : colorOf(name);
  return (
    <Folder
      aria-hidden="true"
      className={className}
      style={{ color }}
      fill={color + "33"}
    />
  );
}
