import { ChevronDown, Minus, SlidersHorizontal } from "lucide-react";
import { useEffect, useState, type MouseEvent } from "react";
import {
  ContextMenu,
  type MenuAnchor,
  type MenuItem,
} from "../components/ContextMenu";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { Prose } from "../components/Prose";
import { ScrollTable } from "../components/ScrollTable";
import { alert, change, cn, empty, outline, primary } from "../components/ui";
import { call } from "../lib/hosts";
import { useHarnesses } from "../settings/preferences";
import { ConfigValue } from "./ConfigValue";
import {
  days,
  fallback,
  labelOf,
  listConfig,
  refusal,
  setConfig,
  type Cell,
  type Config as Found,
  type ConfigChange,
  type Setting,
} from "./sharedConfig";
import { DeploymentReview } from "./DeploymentReview";
import { named } from "../sync/git";
import { startReview, type Review } from "./reviews";
import type { Station } from "./stations";
import {
  firstHeadCell,
  groupHead,
  headCell,
  lead,
  matrix,
  gridRowHead,
  stagedBar,
  tableButton,
} from "./styles";

/** A setting in one harness, or in all of them. */
export type Spot = { setting: Setting; harness: string | null };
const keyOf = ({ setting, harness }: Spot) =>
  setting.id + " " + (harness ?? "");

const dot = "size-1.5 flex-none rounded-full";
const marks = {
  differs: cn(dot, "bg-warn"),
  refused: cn(dot, "border border-warn"),
};

/** One config for every harness, and what each of them has now. */
export function Config({
  station,
  setBusy,
  changed,
  setReceipt,
}: {
  station: Station;
  setBusy: (busy: boolean) => void;
  changed: (station: Station) => void;
  setReceipt: (text: string) => void;
}) {
  const { machine, data } = station;
  const { visible } = useHarnesses(data.harnesses);
  const [found, setFound] = useState<Found>();
  const [draft, setDraft] = useState<Record<string, ConfigChange>>({});
  const [review, setReview] = useState<Review>();
  const [menu, setMenu] = useState<
    MenuAnchor & { key: string; label: string; items: MenuItem[] }
  >();
  const [asking, setAsking] = useState<Spot>();
  const [error, setError] = useState("");
  useEffect(() => {
    let active = true;
    call<Found>(machine, listConfig)
      .then((config) => active && setFound(config))
      .catch((e) => active && setError(String(e)));
    return () => {
      active = false;
    };
    // The library changes with every edit made in the app.
  }, [data]);

  const start = (changes: ConfigChange[], harnesses: string[], all = false) => {
    setReceipt("");
    setError("");
    setBusy(true);
    void startReview(station, setConfig(changes, harnesses, all))
      .then(setReview)
      .catch((e) => setError(String(e)))
      .finally(() => setBusy(false));
  };

  const problem = error && (
    <p role="alert" className={alert}>
      <Prose>{error}</Prose>
    </p>
  );
  if (review)
    return (
      <DeploymentReview
        plans={[review]}
        back={() => setReview(undefined)}
        applied={() => {
          setReview(undefined);
          setDraft({});
          setReceipt("Saved. You can undo this in History.");
        }}
        setBusy={setBusy}
        changed={changed}
      />
    );
  if (!found) return problem || null;
  const { cells, shared, own } = found;
  const tidy = (text: string) => text.replaceAll(data.home + "/", "~/");
  if (found.problem)
    return (
      <p role="alert" className={alert}>
        <Prose>{`Can't read the config. ${tidy(found.problem)}`}</Prose>
      </p>
    );

  const set = visible.flatMap(({ name }) =>
    found.harnesses.filter((h) => h.harness === name && h.ready),
  );
  const names = set
    .filter((host) => !host.problem && !host.note)
    .map((host) => host.harness);
  const problems = set
    .filter((host) => host.problem)
    .map((host) => (
      <p key={host.harness} role="alert" className={alert}>
        <Prose>{`Can't read the settings of ${host.harness}. ${tidy(host.problem!)}`}</Prose>
      </p>
    ));
  const notes = set.filter((host) => host.note);
  if (!names.length)
    return (
      <>
        {problem}
        {problems}
        <div className={cn(empty, "max-w-[430px]")}>
          <SlidersHorizontal />
          <h2>One config for every harness</h2>
          <p>
            None of your harnesses is set up here yet. Start one once, and then
            choose settings for it.
          </p>
        </div>
      </>
    );

  const settings = found.groups.flatMap((group) => group.settings);
  const saved = ({ setting, harness }: Spot): string | undefined =>
    (harness === null ? shared : own[harness])?.[setting.id];
  const configured = (spot: Spot) =>
    saved(spot) ?? saved(everywhere(spot.setting));
  // What the config says once the staged changes are in it.
  const next = (spot: Spot) => {
    const staged = draft[keyOf(spot)];
    return staged ? (staged.value ?? undefined) : saved(spot);
  };
  const everywhere = (setting: Setting): Spot => ({ setting, harness: null });
  const wanted = (spot: Spot) => next(spot) ?? next(everywhere(spot.setting));
  function stage(edits: { spot: Spot; value: string | null }[]) {
    const after = { ...draft };
    for (const { spot, value } of edits) {
      if ((saved(spot) ?? null) === value) delete after[keyOf(spot)];
      else
        after[keyOf(spot)] = {
          setting: spot.setting.id,
          harness: spot.harness,
          value,
        };
    }
    setReceipt("");
    setDraft(after);
  }
  const changes = Object.values(draft);
  const drifted = names.filter((name) =>
    settings.some((setting) => cells[setting.id]?.[name]?.met === false),
  );

  function open(
    e: MouseEvent<HTMLButtonElement>,
    key: string,
    label: string,
    items: MenuItem[],
  ) {
    const r = e.currentTarget.getBoundingClientRect();
    e.currentTarget.focus();
    setMenu(
      menu?.key === key
        ? undefined
        : { x: r.left, y: r.bottom + 4, key, label, items },
    );
  }

  function choices(spot: Spot, cell?: Cell): MenuItem[] {
    const { setting, harness } = spot;
    const mine = next(spot);
    const chosen = wanted(spot) ?? cell?.now.value ?? undefined;
    const choice = (value: string): MenuItem => {
      const why = cell && refusal(setting, cell, value);
      return {
        label: labelOf(setting, value),
        checked: chosen === value,
        disabled: !!why,
        title: why ?? undefined,
        onSelect: () => {
          if (value !== chosen) stage([{ spot, value }]);
        },
      };
    };
    const ask: MenuItem = {
      label: setting.kind === "days" ? "Other…" : "Choose a model…",
      onSelect: () => setAsking(spot),
    };
    const values =
      setting.kind === "days"
        ? [...days, chosen ?? fallback].filter(
            (day, i, all) => day !== fallback && all.indexOf(day) === i,
          )
        : setting.choices.map((c) => c.id);
    const items: MenuItem[] = [
      {
        heading: `${setting.name} in ${harness ?? "every harness"}`,
        about: setting.about,
      },
      ...(setting.kind === "text"
        ? [ask]
        : [
            ...values
              .sort((a, b) =>
                setting.kind === "days"
                  ? (+a || Infinity) - (+b || Infinity)
                  : 0,
              )
              .map(choice),
            ...(setting.kind === "days" ? [ask] : []),
          ]),
      choice(fallback),
    ];
    const says = wanted(spot);
    const more: MenuItem[] = [];
    if (harness && says && cell?.met === false && !draft[keyOf(spot)]) {
      const now = cell.now.value ?? (cell.now.label ? undefined : fallback);
      more.push({
        label: `Write ${labelOf(setting, says)}`,
        onSelect: () =>
          start(
            [
              {
                setting: setting.id,
                harness: mine === undefined ? null : harness,
                value: says,
              },
            ],
            [harness],
          ),
      });
      if (now)
        more.push({
          label: `Keep ${labelOf(setting, now)} here`,
          onSelect: () => stage([{ spot, value: now }]),
        });
    }
    if (mine !== undefined)
      more.push({
        label:
          harness && next(everywhere(setting)) !== undefined
            ? "Same as every harness"
            : "Take out of the config",
        onSelect: () => stage([{ spot, value: null }]),
      });
    return more.length ? [...items, "separator", ...more] : items;
  }

  const copy = (harness: string) =>
    stage(
      settings.flatMap((setting) => {
        const value = cells[setting.id]?.[harness]?.now.value;
        return value && setting.kind !== "text"
          ? [{ spot: everywhere(setting), value }]
          : [];
      }),
    );

  const seen = { differs: false, refused: false, own: false };
  function shown(spot: Spot & { harness: string }, cell: Cell) {
    const { setting, harness } = spot;
    const says = wanted(spot);
    // Without a value of its own, its default can be what the config says.
    const now =
      cell.now.label ??
      (cell.met ? labelOf(setting, configured(spot)!) : "Default");
    const why = says && refusal(setting, cell, says);
    const staged = says !== configured(spot);
    const becomes =
      staged && says && !why
        ? says === fallback
          ? cell.now.label !== null
          : cell.now.value !== says
        : false;
    const text = becomes ? labelOf(setting, says!) : now;
    const mark = staged
      ? why
        ? "refused"
        : undefined
      : cell.why
        ? "refused"
        : cell.met === false
          ? "differs"
          : undefined;
    const mine = next(spot) !== undefined;
    if (mark) seen[mark] = true;
    seen.own ||= mine;
    const about = becomes
      ? `${now} now`
      : mark === "refused"
        ? `The config says ${labelOf(setting, says!)}. ${why || cell.why}`
        : mark === "differs"
          ? `The config says ${labelOf(setting, says!)}`
          : cell.now.label === null
            ? "Nothing is set"
            : "";
    const key = keyOf(spot);
    return (
      <button
        className={cn(
          "h-7.5 w-full max-w-30 gap-1.25 bg-transparent px-1.5 py-0 text-xs hover:bg-bg",
          cell.now.label === null && !cell.met && "text-muted",
          mine && "border border-line",
          becomes && "bg-pale font-medium text-purple hover:bg-pale",
        )}
        aria-label={[`${setting.name} in ${harness}: ${text}`, about]
          .filter(Boolean)
          .join(". ")}
        aria-haspopup="menu"
        aria-expanded={menu?.key === key}
        title={[text, about].filter(Boolean).join(". ")}
        onClick={(e) =>
          open(e, key, `${setting.name} in ${harness}`, choices(spot, cell))
        }
      >
        {mark && <span className={marks[mark]} />}
        <span className="min-w-0 truncate">{text}</span>
      </button>
    );
  }

  const body = found.groups.map((group) => (
    <tbody key={group.name}>
      <tr>
        <th
          scope="rowgroup"
          colSpan={names.length + 2}
          className={cn(groupHead, "text-xs text-muted")}
        >
          <div>{group.name}</div>
        </th>
      </tr>
      {group.settings.map((setting) => {
        const spot = everywhere(setting);
        const key = keyOf(spot);
        const value = next(spot);
        return (
          <tr key={setting.id}>
            <th
              scope="row"
              className={cn(gridRowHead, "py-1")}
              title={setting.about}
            >
              {setting.name}
            </th>
            <td className="border-b border-line bg-surface px-2 py-1">
              {setting.kind === "text" ? (
                <span
                  className="block px-2 text-xs text-muted"
                  title="Each harness has models of its own"
                >
                  By harness
                </span>
              ) : (
                <button
                  className={cn(
                    tableButton,
                    "min-h-7.5 justify-between",
                    value !== undefined && "text-ink",
                    draft[key] && "border-purple bg-pale text-purple",
                  )}
                  aria-label={`${setting.name} in every harness: ${value === undefined ? "Not set" : labelOf(setting, value)}`}
                  aria-haspopup="menu"
                  aria-expanded={menu?.key === key}
                  onClick={(e) =>
                    open(
                      e,
                      key,
                      `${setting.name} in every harness`,
                      choices(spot),
                    )
                  }
                >
                  {value === undefined ? "Not set" : labelOf(setting, value)}
                  <ChevronDown />
                </button>
              )}
            </td>
            {names.map((harness) => {
              const cell = cells[setting.id]?.[harness];
              return (
                <td
                  key={harness}
                  className="border-b border-line bg-surface p-1 text-center"
                >
                  {!cell || cell.none ? (
                    <span
                      className="inline-grid h-7.5 place-items-center text-muted"
                      title={cell?.none ?? undefined}
                    >
                      <Minus className="size-3.5" />
                      <span className="sr-only">
                        {cell?.none ?? "Not available"}
                      </span>
                    </span>
                  ) : (
                    shown({ setting, harness }, cell)
                  )}
                </td>
              );
            })}
          </tr>
        );
      })}
    </tbody>
  ));
  return (
    <>
      {problem}
      {problems}
      <div className="mb-4 flex flex-wrap items-center gap-x-4 gap-y-2">
        <p className={cn(lead, "mb-0 min-w-60 flex-1")}>
          Choose a value once, and RigRune writes it into the settings of every
          harness, under the name it has there. A harness can also have a value
          of its own.
        </p>
        <button
          className={cn(outline, "ml-auto")}
          aria-haspopup="menu"
          aria-expanded={menu?.key === "copy"}
          onClick={(e) =>
            open(e, "copy", "Copy settings from", [
              { heading: "Use its settings in every harness" },
              ...names.map((name) => ({
                label: name,
                icon: <HarnessLogo name={name} className="size-3.75" />,
                onSelect: () => copy(name),
              })),
            ])
          }
        >
          Copy from
          <ChevronDown />
        </button>
      </div>
      {drifted.length > 0 && !changes.length && (
        <div
          className={cn(
            change,
            "flex flex-wrap items-center gap-x-3 gap-y-2 text-sm",
          )}
        >
          <span className="min-w-60 flex-1">
            {named(drifted, 10)} {drifted.length === 1 ? "differs" : "differ"}{" "}
            from the config.
          </span>
          <button
            className={cn(outline, "min-h-8 text-xs")}
            onClick={() => start([], drifted, true)}
          >
            Review and write
          </button>
        </div>
      )}
      <ScrollTable
        table={{ className: matrix }}
        head={
          <tr>
            <th className={cn(firstHeadCell, "w-[1%] max-w-none min-w-0")}>
              Setting
            </th>
            <th className={cn(headCell, "w-34 min-w-34 px-4 text-ink")}>
              Every harness
            </th>
            {names.map((name) => (
              <th
                key={name}
                className={cn(
                  headCell,
                  "w-19.5 min-w-19.5 px-0.5 py-2 text-center font-normal",
                )}
              >
                <HarnessLogo name={name} className="size-4.5" />
                <span className="mt-1 block text-2xs leading-3.5">{name}</span>
              </th>
            ))}
          </tr>
        }
      >
        {body}
      </ScrollTable>
      <div
        className="mx-0.5 mt-2.5 flex flex-wrap gap-x-4.5 gap-y-1.5 text-xs text-muted [&>span]:inline-flex [&>span]:items-center [&>span]:gap-1.75"
        aria-hidden="true"
      >
        {seen.differs && (
          <span>
            <span className={marks.differs} />
            Differs from the config
          </span>
        )}
        {seen.refused && (
          <span>
            <span className={marks.refused} />
            Can't be what the config says
          </span>
        )}
        {seen.own && (
          <span>
            <span className="h-3.5 w-5 rounded-sm border border-line" />
            Has a value of its own
          </span>
        )}
        <span>
          <Minus className="size-3.5" />
          No such setting
        </span>
      </div>
      {notes.length > 0 && (
        <ul className="mx-0.5 mt-4 mb-0 grid list-none gap-1.5 p-0 text-sm text-muted">
          {notes.map((host) => (
            <li key={host.harness} className="flex items-start gap-2">
              <HarnessLogo name={host.harness} className="mt-0.75 size-3.5" />
              <span>{`${host.harness}: ${host.note}`}</span>
            </li>
          ))}
        </ul>
      )}
      {found.exists && (
        <p className="mx-0.5 mt-4 mb-0 text-sm text-muted">
          <Prose>{`The config is in \`${tidy(found.file)}\`.`}</Prose>
        </p>
      )}
      {changes.length > 0 && (
        <div className={stagedBar}>
          <h2 className="m-0 flex items-center gap-2 text-md">
            Staged changes
            <em
              key={changes.length}
              className="inline-block motion-full:animate-tick"
            >
              {changes.length}
            </em>
          </h2>
          <span className="min-w-0 flex-[1_1_200px] overflow-hidden text-xs text-ellipsis whitespace-nowrap text-muted">
            {changes
              .map(({ setting: id, harness, value }) => {
                const setting = settings.find((s) => s.id === id)!;
                return (
                  (value === null
                    ? `${setting.name} out of the config`
                    : `${setting.name}: ${labelOf(setting, value)}`) +
                  (harness ? ` in ${harness}` : "")
                );
              })
              .join(", ")}
          </span>
          <button onClick={() => setDraft({})}>Clear all</button>
          <button className={primary} onClick={() => start(changes, names)}>
            Review {changes.length === 1 ? "change" : "changes"}
          </button>
        </div>
      )}
      {menu && (
        <ContextMenu
          label={menu.label}
          at={menu}
          items={menu.items}
          onClose={() => setMenu(undefined)}
        />
      )}
      {asking && (
        <ConfigValue
          machine={machine}
          spot={asking}
          value={
            wanted(asking) ??
            (asking.harness
              ? cells[asking.setting.id]?.[asking.harness]?.now.value
              : null) ??
            ""
          }
          choose={(value) => stage([{ spot: asking, value }])}
          close={() => setAsking(undefined)}
        />
      )}
    </>
  );
}
