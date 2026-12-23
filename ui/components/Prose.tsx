/** Shows a message with its `quoted` names and commands as code. */
export function Prose({ children }: { children: string }) {
  return children.split(/`([^`\n]+)`/).map((part, i) =>
    i % 2 ? (
      <code key={i} className="inline text-inherit">
        {part}
      </code>
    ) : (
      part
    ),
  );
}
