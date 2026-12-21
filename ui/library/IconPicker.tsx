import { SelectField } from "../components/FilterMenu";
import { useMemo, useState, type ReactNode } from "react";
import { ChevronLeft, ChevronRight, Pencil } from "lucide-react";
import { ColorChoices } from "../components/resources/ColorChoices";
import { typeNames } from "../components/resources/iconColors";
import { primary } from "../components/ui";
import { Dialog } from "../components/Dialog";
import { ResourceIcon } from "../components/resources/ResourceIcon";
import { searchIcons, resolveIcon } from "../components/resources/icons";
import type { Resource, Catalog, Labels } from "../lib/types";

export function IconPicker({
  item,
  catalog,
  update,
  disabled,
}: {
  item: Resource;
  catalog: Catalog;
  update: (ids: string[], edit: (labels: Labels) => void) => void;
  disabled?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const current = catalog.labels[item.id]?.icon;
  const savedColor = catalog.labels[item.id]?.icon_color;
  const resolved = resolveIcon(item, catalog);

  return (
    <>
      <button
        className="relative shrink-0 p-0"
        disabled={disabled}
        aria-label="Change resource icon"
        title="Change resource icon"
        onClick={() => setOpen(true)}
      >
        <ResourceIcon
          kind={item.kind}
          icon={resolved}
          color={savedColor}
          className="size-10 rounded-xl"
        />
        <Pencil className="absolute -right-1 -bottom-1 size-4 rounded-full border border-line bg-surface p-0.5 text-muted" />
      </button>
      {open && (
        <Dialog
          title="Choose resource icon"
          close={() => setOpen(false)}
          className="w-[420px]"
        >
          <IconChoices
            current={current}
            savedColor={savedColor}
            resetLabel="Use resource type color"
            defaultColor={typeNames[item.kind] + " default"}
            preview={(color) => (
              <ResourceIcon
                kind={item.kind}
                icon={resolved}
                color={color}
                className="size-10"
              />
            )}
            automatic={<ResourceIcon icon={resolveIcon(item, catalog, true)} />}
            choose={(id, color) => {
              setOpen(false);
              if (id === current && color === savedColor) return;
              update([item.id], (labels) => {
                if (id) labels.icon = id;
                else delete labels.icon;
                if (color) labels.icon_color = color;
                else delete labels.icon_color;
              });
            }}
          />
        </Dialog>
      )}
    </>
  );
}

export function IconChoices({
  current,
  savedColor,
  defaultColor,
  resetLabel,
  preview,
  automatic,
  choose,
}: {
  current?: string;
  savedColor?: string;
  defaultColor: string;
  resetLabel: string;
  preview: (color?: string) => ReactNode;
  automatic: ReactNode;
  choose: (id?: string, color?: string) => void;
}) {
  const [query, setQuery] = useState("");
  const [color, setColor] = useState(savedColor);
  const [page, setPage] = useState(0);
  const [source, setSource] = useState("");
  const matches = useMemo(() => {
    const results = searchIcons(query);
    return source ? results.filter((icon) => icon.source === source) : results;
  }, [query, source]);
  const size = 42;
  const start = page * size;
  const end = Math.min(start + size, matches.length);
  return (
    <>
      <div className="mb-2 flex items-center gap-3">
        {preview(color)}
        <div className="mr-auto min-w-0">
          <div className="font-semibold text-sm">Icon color</div>
          <small className="block truncate">
            {color?.toUpperCase() ?? defaultColor}
          </small>
        </div>
        <button
          className={primary}
          disabled={color === savedColor}
          onClick={() => choose(current, color)}
        >
          Apply color
        </button>
      </div>
      <div className="mb-3 border-b border-line pb-3">
        <ColorChoices
          label="Icon color"
          value={color}
          resetLabel={resetLabel}
          onChange={setColor}
        />
      </div>
      <div className="flex items-center gap-2">
        <input
          type="search"
          aria-label="Search icons"
          placeholder="Search icons…"
          value={query}
          onChange={(e) => {
            setPage(0);
            setQuery(e.target.value);
          }}
          className="min-w-0 flex-1"
        />
        <SelectField
          label="Icon library"
          className="w-36"
          value={source}
          onChange={(next) => {
            setPage(0);
            setSource(next);
          }}
          options={[
            { value: "", label: "All libraries" },
            "Simple Icons",
            "Lucide",
            "Lobe",
          ]}
        />
      </div>
      <button
        className="my-3 w-full justify-start aria-pressed:bg-pale aria-pressed:text-purple"
        aria-pressed={!current}
        onClick={() => choose(undefined, color)}
      >
        {automatic}
        Automatic
      </button>
      <div
        key={source + ":" + page + ":" + query}
        className="grid max-h-[clamp(96px,calc(calc(84vh/var(--ui-scale))-350px),286px)] grid-cols-[repeat(auto-fill,minmax(46px,1fr))] gap-1 overflow-y-auto p-1"
      >
        {matches.slice(start, end).map((icon) => (
          <button
            key={icon.id}
            title={icon.label + " · " + icon.source}
            aria-label={icon.label}
            aria-pressed={current === icon.id}
            className="p-1.5 aria-pressed:ring-2 aria-pressed:ring-purple"
            onClick={() => choose(icon.id, color)}
          >
            <ResourceIcon icon={icon} />
          </button>
        ))}
        {!matches.length && (
          <small className="col-span-full">No matching icons</small>
        )}
      </div>
      <div className="mt-3 flex items-center gap-1 border-t border-line pt-2">
        <small className="mr-auto" aria-live="polite">
          {matches.length
            ? start +
              1 +
              "–" +
              end +
              " of " +
              matches.length.toLocaleString() +
              " icons"
            : "0 icons"}
        </small>
        <button
          aria-label="Previous icons"
          disabled={page === 0}
          onClick={() => setPage(page - 1)}
        >
          <ChevronLeft />
        </button>
        <button
          aria-label="Next icons"
          disabled={end === matches.length}
          onClick={() => setPage(page + 1)}
        >
          <ChevronRight />
        </button>
      </div>
    </>
  );
}
