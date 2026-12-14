import { Copy, Link2 } from "lucide-react";
import type { CatalogSettings } from "./Paths";
import { cn, outline } from "../components/ui";

const methods = [
  {
    copy: false,
    name: "Symlink",
    icon: Link2,
    description:
      "Link to the original. Source edits appear immediately at every linked destination.",
  },
  {
    copy: true,
    name: "Copy",
    icon: Copy,
    description:
      "Keep a separate copy. To apply source edits, rescan and review the update in Deploy.",
  },
];

export function DeploymentSettings({ snapshot, busy, save }: CatalogSettings) {
  const copy = snapshot.catalog.copy_deployments;
  if (copy === undefined)
    return <p>Update RigRune on this machine to choose a deployment method.</p>;
  return (
    <>
      <div
        role="group"
        aria-label="Deployment method"
        className="grid grid-cols-2 gap-4"
      >
        {methods.map(({ copy: value, name, icon: Icon, description }) => (
          <button
            key={name}
            disabled={busy}
            aria-pressed={value === copy}
            aria-label={name}
            className={cn(
              outline,
              "flex-col items-start justify-start gap-2 p-5 text-left whitespace-normal aria-pressed:border-purple aria-pressed:bg-pale aria-pressed:text-purple",
            )}
            onClick={() => {
              if (value !== copy)
                save((c) => {
                  c.copy_deployments = value;
                });
            }}
          >
            <span className="flex w-full items-center gap-2 text-base">
              <Icon />
              {name}
              <span
                aria-hidden
                className={cn(
                  "ml-auto size-4 rounded-full border border-muted",
                  value === copy && "border-[5px] border-purple",
                )}
              />
            </span>
            <span className="w-full font-normal leading-relaxed whitespace-normal text-muted">
              {description}
            </span>
          </button>
        ))}
      </div>
      <p className="mt-5">
        Existing deployments keep their method. To switch one, disable it and
        deploy again. MCP servers still use the harness configuration file.
      </p>
      <p>RigRune checks for local edits before replacing or removing a copy.</p>
    </>
  );
}
