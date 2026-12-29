import type { ComponentProps, ReactNode } from "react";
import { listPage } from "../components/ui";
import { useDeleteResources } from "../library/useDeleteResources";
import { McpServers } from "../mcp/McpServers";
import type { LibraryWorkspace } from "./useLibraryWorkspace";

/** The MCP servers page, with the library's own way to delete a resource. */
export function McpPage({
  model,
  error,
  ...props
}: Omit<ComponentProps<typeof McpServers>, "update" | "remove" | "notice"> & {
  model: LibraryWorkspace;
  error: ReactNode;
}) {
  const { notice, dialog, remove } = useDeleteResources(model);
  return (
    <main data-page="mcp" className={listPage}>
      {dialog}
      <McpServers
        {...props}
        update={model.actions.update}
        remove={remove}
        notice={
          <>
            {error}
            {notice}
          </>
        }
      />
    </main>
  );
}
