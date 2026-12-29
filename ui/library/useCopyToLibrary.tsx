import { X } from "lucide-react";
import { useState } from "react";
import type { LibraryWorkspace } from "../app/useLibraryWorkspace";
import { cn, line } from "../components/ui";
import { leafOf } from "../lib/collections";
import { deployable, displayName } from "../lib/kinds";
import type { Resource } from "../lib/types";

export type Copying = {
  /** Whether the library could have what only a harness or a project has. */
  able: (item: Resource) => boolean;
  copy?: (ids: string[]) => void;
};

/** Gives the library its own copy, which collections use from then on. */
export function useCopyToLibrary(
  model: LibraryWorkspace,
  show: (id: string) => void,
) {
  const {
    snapshot,
    source,
    index: { labels, copies },
    library: { busy, load },
    selection: { setSelected },
  } = model;
  const [copied, setCopied] = useState<{ version: number; text: string }>();
  function copy(ids: string[]) {
    const { items } = source.inventory;
    const before = new Set(items.map((r) => r.id));
    const [first, ...others] = items.filter((r) => ids.includes(r.id));
    const groups = [...new Set(ids.flatMap((id) => labels(id).groups))];
    const user =
      groups.length === 1 ? leafOf(groups[0]) + " uses" : "its collections use";
    void load(
      { action: "copytolibrary", version: snapshot.version, ids },
      (data) => {
        setSelected([]);
        const text = others.length
          ? ids.length +
            " resources are in your library now" +
            (groups.length ? ", and their collections use those copies." : ".")
          : displayName(first) +
            " is in your library now" +
            (groups.length ? ", and " + user + " that copy." : ".");
        setCopied({ version: data.version, text });
        if (others.length) return;
        // The library could have had the same one, so it isn't always new.
        const copies = data.inventory.items.filter(
          (r) =>
            r.scope === "Source" &&
            r.kind === first.kind &&
            r.name === first.name,
        );
        const own = copies.find((r) => !before.has(r.id)) ?? copies[0];
        if (own) show(own.id);
      },
    );
  }
  function able({ id, kind, scope }: Resource) {
    if (scope !== "Home" && scope !== "Project") return false;
    if (!deployable(kind) || snapshot.inventory.shared?.[id]) return false;
    // With the same one in the library, only a collection could need it.
    const known = copies.get(id)?.some((r) => r.scope === "Source");
    return !known || labels(id).groups.length > 0;
  }
  const copying: Copying = {
    able,
    copy: busy || snapshot.history.pending ? undefined : copy,
  };
  return {
    copying,
    notice: copied?.version === snapshot.version && (
      <div
        role="status"
        className={cn(
          line,
          "bg-mint py-0.75 pr-4.75 pl-6.5 text-sm text-green max-[1150px]:pl-4",
        )}
      >
        <span className="mr-auto min-w-0 wrap-anywhere">{copied.text}</span>
        <button aria-label="Dismiss" onClick={() => setCopied(undefined)}>
          <X />
        </button>
      </div>
    ),
  };
}
