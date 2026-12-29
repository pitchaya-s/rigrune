import { displayName, kindName } from "../lib/kinds";
import {
  ArrowLeftRight,
  BookMarked,
  ChartNoAxesCombined,
  Columns3,
  Compass,
  FolderPlus,
  Folders,
  GitBranch,
  History,
  Layers,
  LayoutGrid,
  List,
  Monitor,
  MessagesSquare,
  NotebookPen,
  Plus,
  RefreshCw,
  Search,
  Server,
  Settings,
  ShieldBan,
  SlidersHorizontal,
  Users,
  Wallet,
} from "lucide-react";
import {
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { CollectionFolder } from "../components/CollectionFolder";
import { MemberIcon } from "../components/resources/ResourceIcon";
import { bareInput, cn } from "../components/ui";
import { local, type Machine } from "../lib/hosts";
import type { Mode } from "../deploy/Workspace";
import type { UsagePlace } from "../usage/Usage";
import { all, type Page } from "./navigation";
import { place } from "../library/place";
import type { LibraryWorkspace } from "./useLibraryWorkspace";
import type { useNavigation } from "./useNavigation";

type Entry = {
  key: string;
  label: string;
  /** Where it is, or what it belongs to. */
  detail?: string;
  /** Other words that find it. */
  words?: string;
  type: string;
  icon: ReactNode;
  run: () => void;
};

const wordBreak = /[^\p{L}\p{N}]+/u;
const wordsOf = new WeakMap<Entry, string>();

/** Every word that finds an entry, each after a space. Splitting is slow. */
function searchable(entry: Entry) {
  let words = wordsOf.get(entry);
  if (words === undefined) {
    words = ["", entry.label, entry.detail, entry.type, entry.words]
      .join(" ")
      .toLowerCase()
      .split(wordBreak)
      .join(" ");
    wordsOf.set(entry, words);
  }
  return words;
}

/** Best match first: the whole name, its start, a word in it, then the rest. */
function rank(entry: Entry, query: string) {
  const label = entry.label.toLowerCase();
  if (label === query) return 0;
  if (label.startsWith(query)) return 1;
  const at = label.indexOf(query);
  if (at > 0) return /[a-z0-9]/.test(label[at - 1]) ? 3 : 2;
  // Elsewhere, a term has to start a word. Descriptions are long enough that
  // a few letters would match most of them.
  const words = searchable(entry);
  return query.split(wordBreak).every((term) => words.includes(" " + term))
    ? 4
    : -1;
}

/** Jump to any page, collection, resource or machine from the keyboard. */
export function QuickOpen({
  model,
  navigation,
  openMode,
  openUsage,
  known,
  connect,
  close,
}: {
  model: LibraryWorkspace;
  navigation: ReturnType<typeof useNavigation>;
  openMode: (mode: Mode) => void;
  openUsage: (place: UsagePlace) => void;
  known: Machine[];
  connect: (machine: Machine) => void;
  close: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const id = useId();
  const [query, setQuery] = useState("");
  const [chosen, setChosen] = useState(0);
  useLayoutEffect(() => {
    const shown = dialog.current!;
    shown.showModal();
    return () => shown.close();
  }, []);
  const { snapshot, library } = model;
  const { machine, load } = library;
  const entries = useMemo<Entry[]>(() => {
    const { navigate, show } = model.actions;
    const { open } = model.dialogs;
    const { catalog, inventory } = snapshot;
    const page = (label: string, to: Page, icon: ReactNode, words = "") => ({
      key: "page:" + to,
      type: "Page",
      label,
      icon,
      words,
      run: () => navigation.changePage(to),
    });
    const at = (
      label: string,
      run: () => void,
      icon: ReactNode,
      words = "",
    ) => ({ key: "page:" + label, type: "Page", label, icon, words, run });
    return [
      {
        key: "page:library",
        type: "Page",
        label: all,
        icon: <List />,
        words: "library",
        run: () => navigate(all),
      },
      page("Discover", "discover", <Compass />, "install marketplace"),
      page("MCP servers", "mcp", <Server />),
      page(
        "Sessions",
        "sessions",
        <MessagesSquare />,
        "resume history chats conversations search",
      ),
      page("Memory", "memory", <NotebookPen />, "notes claude remember"),
      page("Deploy", "deploy", <LayoutGrid />, "projects places update"),
      at(
        "Compare machines",
        () => openMode("Compare"),
        <ArrowLeftRight />,
        "deploy copy differences",
      ),
      at(
        "Config",
        () => openMode("Config"),
        <SlidersHorizontal />,
        "deploy model harness settings",
      ),
      at(
        "Permissions",
        () => openMode("Permissions"),
        <ShieldBan />,
        "deploy commands deny allow",
      ),
      at(
        "Machines",
        () => openMode("Machines"),
        <Monitor />,
        "deploy ssh computers",
      ),
      at(
        "Git sync",
        () => openMode("Git"),
        <GitBranch />,
        "deploy repository pull push",
      ),
      at(
        "Usage",
        () => openUsage("Overview"),
        <ChartNoAxesCombined />,
        "tokens cost overview",
      ),
      at("Context", () => openUsage("Context"), <Layers />, "usage tokens"),
      at("Budgets", () => openUsage("Budgets"), <Wallet />, "usage cost rates"),
      at(
        "Accounts",
        () => openUsage("Accounts"),
        <Users />,
        "usage sign in limits quota resets",
      ),
      at(
        "Harnesses",
        () => openUsage("Harnesses"),
        <Columns3 />,
        "usage versions sign in update",
      ),
      {
        key: "page:settings",
        type: "Page",
        label: "Settings",
        icon: <Settings />,
        words: "preferences theme",
        run: () => open("settings"),
      },
      {
        key: "page:history",
        type: "Page",
        label: "History",
        icon: <History />,
        words: "undo restore",
        run: () => open("history"),
      },
      {
        key: "action:create",
        type: "Action",
        label: "New skill, agent, command or MCP server",
        icon: <Plus />,
        words: "create add resource",
        run: () => open("create"),
      },
      {
        key: "action:collection",
        type: "Action",
        label: "New collection",
        icon: <FolderPlus />,
        words: "create group",
        run: () => open("new"),
      },
      {
        key: "action:folder",
        type: "Action",
        label: "New folder",
        icon: <Folders />,
        words: "group collections",
        run: () => open("folder"),
      },
      {
        key: "action:rescan",
        type: "Action",
        label: "Rescan",
        icon: <RefreshCw />,
        words: "refresh reload",
        run: () => void load(),
      },
      ...catalog.groups.map((name) => ({
        key: "group:" + name,
        type: "Collection",
        label: name,
        icon: <CollectionFolder name={name} catalog={catalog} />,
        run: () => navigate("group:" + name),
      })),
      ...Object.keys(catalog.filters).map((name) => ({
        key: "saved:" + name,
        type: "Filter",
        label: name,
        icon: <BookMarked />,
        run: () => navigate("saved:" + name),
      })),
      ...[local, ...known]
        .filter((m) => m.alias !== machine.alias)
        .map((m) => ({
          key: "machine:" + m.alias,
          type: "Machine",
          label: m.alias || "This computer",
          icon: m.alias ? <Server /> : <Monitor />,
          words: "switch",
          run: () => connect(m),
        })),
      ...inventory.items.map((r) => ({
        key: "resource:" + r.id,
        type: kindName(r.kind),
        label: displayName(r),
        detail: place(r, snapshot),
        words: r.description,
        icon: <MemberIcon item={r} catalog={catalog} />,
        run: () => show(r.id),
      })),
    ];
  }, [snapshot, known, machine]);
  const text = query.trim().toLowerCase();
  const found = useMemo(
    () =>
      text
        ? entries
            .map((entry) => ({ entry, score: rank(entry, text) }))
            .filter((match) => match.score >= 0)
            .sort((a, b) => a.score - b.score)
            .slice(0, 50)
            .map((match) => match.entry)
        : // Before typing, list what has no other shortcut to it.
          entries.filter((e) => e.type === "Page" || e.type === "Action"),
    [entries, text],
  );
  const current = Math.min(chosen, found.length - 1);
  function choose(entry?: Entry) {
    if (!entry) return;
    close();
    // Pages and dialogs open behind Settings, so leave it first.
    navigation.closeSettings();
    entry.run();
  }
  function move(to: number) {
    const next = (to + found.length) % found.length;
    setChosen(next);
    list.current?.children[next]?.scrollIntoView({ block: "nearest" });
  }
  function keys(e: KeyboardEvent) {
    if (e.key === "ArrowDown") move(current + 1);
    else if (e.key === "ArrowUp") move(current - 1);
    else if (e.key === "Enter") choose(found[current]);
    else if ((e.ctrlKey || e.metaKey) && e.key === "k") close();
    else return;
    e.preventDefault();
  }
  return (
    <dialog
      ref={dialog}
      aria-label="Go to"
      className="mt-[12vh] w-[min(600px,92%)] overflow-hidden p-0"
      onCancel={(e) => {
        e.preventDefault();
        close();
      }}
      // The dialog has no padding, so only its backdrop is a direct target.
      onPointerDown={(e) => e.target === e.currentTarget && close()}
      onKeyDown={keys}
    >
      <div className="flex items-center gap-2.5 border-b border-line px-4 text-muted">
        <Search className="size-4.5 shrink-0" />
        <input
          autoFocus
          role="combobox"
          aria-label="Go to a page, collection or resource"
          aria-expanded
          aria-controls={id}
          aria-activedescendant={found.length ? id + current : undefined}
          autoComplete="off"
          spellCheck={false}
          className={cn(bareInput, "min-h-12 flex-1 text-md")}
          placeholder="Go to a page, collection or resource…"
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setChosen(0);
            list.current?.scrollTo(0, 0);
          }}
        />
        <kbd>Esc</kbd>
      </div>
      <div
        ref={list}
        id={id}
        role="listbox"
        aria-label="Results"
        className="max-h-[min(52vh,420px)] overflow-auto p-1.5 [scrollbar-width:thin]"
      >
        {found.map((entry, i) => (
          <div
            key={entry.key}
            id={id + i}
            role="option"
            aria-selected={i === current}
            className="flex min-h-9.5 cursor-pointer items-center gap-2.75 rounded-md px-2.5 text-sm aria-selected:bg-bg [&>svg]:size-4 [&>svg]:shrink-0 [&>svg]:text-muted"
            onPointerMove={() => i !== current && setChosen(i)}
            onClick={() => choose(entry)}
          >
            <span className="grid w-6 shrink-0 place-items-center [&>svg]:size-4 [&>svg]:text-muted">
              {entry.icon}
            </span>
            <span className="max-w-[60%] shrink-0 truncate font-medium">
              {entry.label}
            </span>
            <span
              className="min-w-0 flex-1 truncate text-xs text-muted"
              title={entry.detail}
            >
              {entry.detail}
            </span>
            <small className="shrink-0">{entry.type}</small>
          </div>
        ))}
      </div>
      {!found.length && (
        <p className="m-0 px-4 pt-3 pb-6 text-center text-sm text-muted">
          Nothing here matches “{query.trim()}”.
        </p>
      )}
    </dialog>
  );
}
