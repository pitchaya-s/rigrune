import type { ComponentProps, ReactNode } from "react";
import { listPage } from "../components/ui";
import { useCopyToLibrary } from "../library/useCopyToLibrary";
import { useDeleteResources } from "../library/useDeleteResources";
import { McpServers } from "../mcp/McpServers";
import type { LibraryWorkspace } from "./useLibraryWorkspace";

/** The MCP servers page, with the library's own way to copy and delete. */
export function McpPage({
  model,
  error,
  show,
  ...props
}: Omit<
  ComponentProps<typeof McpServers>,
  "update" | "remove" | "copying" | "notice"
> & {
  model: LibraryWorkspace;
  error: ReactNode;
  /** Select a server. */
  show: (id: string) => void;
}) {
  const { copying, notice: copied } = useCopyToLibrary(model, show);
  const { notice, dialog, remove } = useDeleteResources(model);
  return (
    <main data-page="mcp" className={listPage}>
      {dialog}
      <McpServers
        {...props}
        update={model.actions.update}
        remove={remove}
        copying={copying}
        notice={
          <>
            {error}
            {notice}
            {copied}
          </>
        }
      />
    </main>
  );
}
