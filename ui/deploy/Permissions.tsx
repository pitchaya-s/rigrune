import {
  Ban,
  CornerDownRight,
  Hand,
  Minus,
  ShieldBan,
  Trash2,
} from "lucide-react";
import { useEffect, useState } from "react";
import {
  ContextMenu,
  MenuButton,
  type MenuAnchor,
  type MenuItem,
} from "../components/ContextMenu";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { Prose } from "../components/Prose";
import { ScrollTable } from "../components/ScrollTable";
import { alert, cn, empty, primary } from "../components/ui";
import { call } from "../lib/hosts";
import { useHarnesses } from "../settings/preferences";
import { AddRule, decisions } from "./AddRule";
import { DeploymentReview } from "./DeploymentReview";
import { RanCommands } from "./RanCommands";
import {
  listRules,
  setRules,
  type Decision,
  type Host,
  type Rule,
  type RuleChange,
  type Rules,
} from "./rules";
import { startReview, type Review } from "./reviews";
import type { Station } from "./stations";
import { firstHeadCell, headCell, lead, matrix, rowHead } from "./styles";

const marks: Record<Decision, string> = {
  block: "bg-danger-fill text-white",
  ask: "bg-warn text-surface",
};
const socket =
  "inline-grid size-4.5 flex-none place-items-center rounded-full [&>svg]:size-2.75! [&>svg]:stroke-[2.75]";

function Mark({ decision }: { decision?: Decision }) {
  return (
    <span
      className={cn(
        socket,
        decision
          ? marks[decision]
          : "border border-[color-mix(in_srgb,var(--line),var(--muted)_45%)] group-hover:border-purple",
      )}
    >
      {decision === "block" ? <Ban /> : decision === "ask" ? <Hand /> : null}
    </span>
  );
}

const states = { block: "Blocked", ask: "Asks first" };

/** Commands that harnesses may not run, or have to ask about first. */
export function Permissions({
  station,
  adding,
  setAdding,
  setListed,
  setBusy,
  changed,
  setReceipt,
}: {
  station: Station;
  /** The Add button sits in the page's header. */
  adding: boolean;
  setAdding: (open: boolean) => void;
  /** Whether the table is on screen, with room for another rule. */
  setListed: (listed: boolean) => void;
  setBusy: (busy: boolean) => void;
  changed: (station: Station) => void;
  setReceipt: (text: string) => void;
}) {
  const { machine, data } = station;
  const { visible } = useHarnesses(data.harnesses);
  const [found, setFound] = useState<Rules>();
  const [review, setReview] = useState<Review>();
  const [menu, setMenu] = useState<
    MenuAnchor & { rule: Rule; host: Host; key: string }
  >();
  const [error, setError] = useState("");
  useEffect(() => {
    let active = true;
    call<Rules>(machine, listRules)
      .then((rules) => active && setFound(rules))
      .catch((e) => active && setError(String(e)));
    return () => {
      active = false;
    };
    // The library changes with every edit made in the app.
  }, [data]);
  const listed = !review && !!found?.rules.length;
  useEffect(() => {
    setListed(listed);
    return () => setListed(false);
  }, [listed]);

  async function open(changes: RuleChange[]) {
    setReceipt("");
    setError("");
    setReview(await startReview(station, setRules(changes)));
  }
  const start = (changes: RuleChange[]) => {
    setBusy(true);
    void open(changes)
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
          setReceipt("Saved. You can undo this in History.");
        }}
        setBusy={setBusy}
        changed={changed}
      />
    );
  if (!found) return problem || null;

  const hosts = visible
    .map(({ name }) => found.harnesses.find((h) => h.harness === name))
    .filter((host) => !!host?.ready) as Host[];
  const dialog = adding && (
    <AddRule hosts={hosts} review={open} close={() => setAdding(false)} />
  );
  const unread = hosts.filter((host) => host.problem);
  const problems = unread.map((host) => (
    <p key={host.harness} role="alert" className={alert}>
      <Prose>{`Can't read the rules of ${host.harness}. ${host.problem!.replaceAll(data.home + "/", "~/")}`}</Prose>
    </p>
  ));
  const all = (command: string, decision: Decision | null) =>
    hosts
      .filter((host) =>
        decision === "ask" ? host.asks : host.blocks || decision === null,
      )
      .map(({ harness }) => ({ command, harness, decision }));
  const ran = hosts.length > 0 && (
    <RanCommands
      machine={machine}
      hosts={hosts}
      rules={found}
      set={(command, decision) => start(all(command, decision))}
    />
  );
  if (!found.rules.length)
    return (
      <>
        {problem}
        {problems}
        <div className={cn(empty, "max-w-[430px]")}>
          <ShieldBan />
          <h2>Commands agents may not run</h2>
          <p>
            {hosts.length
              ? "Block git push, or have every harness ask before npm publish. One rule goes into the settings of each harness you choose."
              : "None of your harnesses is set up here yet. Start one once, and then add rules for it."}
          </p>
          {hosts.length > 0 && (
            <button className={primary} onClick={() => setAdding(true)}>
              Add rule
            </button>
          )}
        </div>
        {ran}
        {dialog}
      </>
    );

  const cellItems = ({
    rule,
    host,
  }: {
    rule: Rule;
    host: Host;
  }): MenuItem[] => {
    const cell = rule.harnesses[host.harness];
    const own = cell && !cell.by ? cell.decision : undefined;
    const choice = (decision: Decision | null): MenuItem => ({
      label: decision ? decisions[decision] : "No rule",
      checked: decision ? own === decision : !own,
      disabled: decision === "ask" && !host.asks,
      onSelect: () => {
        if (decision !== (own ?? null))
          start([{ command: rule.command, harness: host.harness, decision }]);
      },
    });
    return [
      { heading: `${rule.command} in ${host.harness}` },
      choice("block"),
      choice("ask"),
      choice(null),
    ];
  };
  const seen = found.rules.flatMap((r) => Object.values(r.harnesses));
  const notes = hosts.filter((host) => host.note);
  return (
    <>
      {problem}
      {problems}
      <p className={lead}>
        A rule covers every command that starts with these words. It stops
        accidents, not a determined agent: <code>git -C . push</code> gets past
        a rule for <code>git push</code>.
      </p>
      <ScrollTable
        table={{ className: matrix }}
        head={
          <tr>
            <th className={cn(firstHeadCell, "w-[1%] max-w-none min-w-0")}>
              Command
            </th>
            {hosts.map(({ harness }) => (
              <th
                key={harness}
                className={cn(
                  headCell,
                  "w-19.5 min-w-19.5 px-0.5 py-2 text-center font-normal",
                )}
              >
                <HarnessLogo name={harness} className="size-4.5" />
                <span className="mt-1 block text-2xs leading-3.5">
                  {harness}
                </span>
              </th>
            ))}
          </tr>
        }
      >
        <tbody>
          {found.rules.map((rule) => (
            <tr key={rule.command}>
              <th
                scope="row"
                className={cn(
                  rowHead,
                  "z-1 max-w-none min-w-0 py-1 pr-1 whitespace-nowrap",
                )}
              >
                <span className="flex items-center justify-between gap-1">
                  {rule.command ? (
                    <code className="bg-transparent p-0">{rule.command}</code>
                  ) : (
                    "Every command"
                  )}
                  {rule.command && (
                    <MenuButton
                      label={`More actions for ${rule.command}`}
                      menu={`Actions for ${rule.command}`}
                      end
                      items={[
                        {
                          label: "Block everywhere",
                          icon: <Ban />,
                          onSelect: () => start(all(rule.command, "block")),
                        },
                        {
                          label: "Ask first everywhere",
                          icon: <Hand />,
                          onSelect: () => start(all(rule.command, "ask")),
                        },
                        "separator",
                        {
                          label: "Remove rule",
                          icon: <Trash2 />,
                          danger: true,
                          onSelect: () =>
                            start(
                              all(rule.command, null).filter(
                                ({ harness }) =>
                                  rule.harnesses[harness] &&
                                  !rule.harnesses[harness].by,
                              ),
                            ),
                        },
                      ]}
                    />
                  )}
                </span>
              </th>
              {hosts.map((host) => {
                const cell = rule.harnesses[host.harness];
                const state = cell ? states[cell.decision] : "No rule";
                const key = rule.command + " " + host.harness;
                return (
                  <td
                    key={host.harness}
                    className="border-b border-line bg-surface p-1 text-center"
                  >
                    {!host.blocks || host.problem ? (
                      <span
                        className="inline-grid h-8 place-items-center text-muted"
                        title={
                          host.problem
                            ? "Its rules can't be read"
                            : (host.note ?? undefined)
                        }
                      >
                        <Minus className="size-3.5" />
                        <span className="sr-only">Not available</span>
                      </span>
                    ) : (
                      <button
                        className="group h-8 w-full gap-1 bg-transparent px-1 py-0 text-xs text-muted hover:bg-bg [&_svg]:size-3.25"
                        aria-label={[rule.command, host.harness, state].join(
                          " · ",
                        )}
                        aria-haspopup="menu"
                        aria-expanded={menu?.key === key}
                        disabled={!rule.command}
                        title={
                          cell
                            ? `${state}${cell.by ? ` by the rule for ${cell.by}` : ""}, in ${cell.file.replace(data.home + "/", "~/")}`
                            : "No rule. Select to add one"
                        }
                        onClick={(e) => {
                          const r = e.currentTarget.getBoundingClientRect();
                          e.currentTarget.focus();
                          setMenu(
                            menu?.key === key
                              ? undefined
                              : { x: r.left, y: r.bottom + 4, rule, host, key },
                          );
                        }}
                      >
                        <Mark decision={cell?.decision} />
                        {cell?.by && <CornerDownRight />}
                      </button>
                    )}
                  </td>
                );
              })}
            </tr>
          ))}
        </tbody>
      </ScrollTable>
      <div
        className="mx-0.5 mt-2.5 flex flex-wrap gap-x-4.5 gap-y-1.5 text-xs text-muted [&>span]:inline-flex [&>span]:items-center [&>span]:gap-1.75"
        aria-hidden="true"
      >
        {(["block", "ask"] as const)
          .filter((decision) => seen.some((c) => c.decision === decision))
          .map((decision) => (
            <span key={decision}>
              <Mark decision={decision} />
              {states[decision]}
            </span>
          ))}
        <span>
          <Mark />
          No rule
        </span>
        {seen.some((cell) => cell.by) && (
          <span>
            <CornerDownRight className="size-3.5" />
            By a rule for a shorter command
          </span>
        )}
      </div>
      {notes.length > 0 && (
        <ul className="mx-0.5 mt-4 mb-0 grid list-none gap-1.5 p-0 text-sm text-muted">
          {notes.map((host) => (
            <li key={host.harness} className="flex items-start gap-2">
              <HarnessLogo name={host.harness} className="mt-0.75 size-3.5" />
              <span>
                <Prose>{`${host.harness}: ${host.note}`}</Prose>
              </span>
            </li>
          ))}
        </ul>
      )}
      {ran}
      {menu && (
        <ContextMenu
          label={`Rule for ${menu.rule.command} in ${menu.host.harness}`}
          at={menu}
          items={cellItems(menu)}
          onClose={() => setMenu(undefined)}
        />
      )}
      {dialog}
    </>
  );
}
