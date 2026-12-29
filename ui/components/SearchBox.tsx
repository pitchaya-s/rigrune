import { Search } from "lucide-react";
import { shortcut } from "../lib/shortcuts";
import { bareInput, cn, inputBox } from "./ui";

/** The search field below the header of a page, the same on every page. */
export function SearchBox({
  label,
  placeholder = label,
  value,
  onChange,
  className,
  autoFocus,
}: {
  label: string;
  placeholder?: string;
  value: string;
  onChange: (value: string) => void;
  className?: string;
  autoFocus?: boolean;
}) {
  return (
    <label
      className={cn(searchBox, className)}
      title={`${label} (${shortcut("F")})`}
    >
      <Search />
      <input
        type="search"
        autoFocus={autoFocus}
        aria-label={label}
        className={cn(bareInput, "min-w-0 flex-1 py-1 text-ellipsis")}
        placeholder={placeholder}
        value={value}
        onChange={(e) => onChange(e.target.value)}
      />
    </label>
  );
}

export const searchBox = cn(
  inputBox,
  "m-0 mr-2 min-h-8.5 max-w-80 min-w-40 flex-[1_1_10rem] rounded-md bg-surface font-normal [&>svg]:size-4",
);
