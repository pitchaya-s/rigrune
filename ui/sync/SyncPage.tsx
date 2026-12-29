import { Plus } from "lucide-react";
import { useState, type ComponentProps } from "react";
import { PageHeader } from "../components/WorkspacePanels";
import { primary } from "../components/ui";
import { GitSync } from "./GitSync";

/** Git sync, with the button for another repository in its header. */
export function SyncPage({
  busy,
  ...props
}: Omit<
  ComponentProps<typeof GitSync>,
  "connecting" | "setConnecting" | "setListed"
> & { busy: boolean }) {
  const [connecting, setConnecting] = useState(false);
  const [listed, setListed] = useState(false);
  return (
    <fieldset className="min-w-0 border-0 p-0 wrap-anywhere" disabled={busy}>
      <PageHeader scrolls title="Git sync">
        {listed && (
          <button
            className={primary}
            aria-haspopup="dialog"
            onClick={() => setConnecting(true)}
          >
            <Plus /> Connect repository
          </button>
        )}
      </PageHeader>
      <GitSync
        {...props}
        connecting={connecting}
        setConnecting={setConnecting}
        setListed={setListed}
      />
    </fieldset>
  );
}
