import { short } from "./navigation";

type Notice = { path: string; text: string; folder?: string };

const LINKED =
  /^(.+?) · linked to (.+)\. Use Add folder to index (.+) if you trust it\.$/;
const parent = (path: string) => path.slice(0, path.lastIndexOf("/"));

/**
 * Scan warnings read "path · reason". Dotfiles managers often link every
 * resource on its own, so links are grouped by the folder to add for them.
 */
export function notices(warnings: string[], home: string): Notice[] {
  const links: { from: string; folder: string; skill: boolean }[] = [];
  const rest: Notice[] = [];
  for (const warning of warnings) {
    const [, from, to, named] = LINKED.exec(warning) ?? [];
    if (from) {
      const skill = named === "this location";
      links.push({ from, folder: skill ? to : named, skill });
      continue;
    }
    const at = warning.indexOf(" · ");
    let path = at < 0 ? "" : warning.slice(0, at);
    let reason = warning.slice(at < 0 ? 0 : at + 3);
    if (reason.startsWith("/")) [path, reason] = [reason, path];
    rest.push({
      path,
      text: reason[0].toUpperCase() + reason.slice(1).replace(/\.$/, "") + ".",
    });
  }
  // Several skills linked one by one come from the folder above them.
  const folders = links.map(({ from, folder, skill }) => {
    const above = parent(folder);
    const together = links.filter(
      (l) =>
        l.skill &&
        parent(l.from) === parent(from) &&
        parent(l.folder) === above,
    );
    return skill && together.length > 1 && above !== home ? above : folder;
  });
  // Adding a folder also covers its skills, agents and commands folders.
  const groups = new Map<string, string[]>();
  links.forEach(({ from }, i) => {
    const above = folders[i].replace(/\/skills$/, "");
    const folder = folders.includes(above) ? above : folders[i];
    groups.set(folder, [...(groups.get(folder) ?? []), from]);
  });
  const linked = [...groups].map(([folder, from]) => {
    const places = [...new Set(from.length > 1 ? from.map(parent) : from)];
    return {
      path: places.map((p) => short(p, home)).join(", "),
      text: `${from.length > 1 ? from.length + " links lead" : "Links"} to ${short(folder, home)}, which isn't in your resource folders. Add it if you trust it.`,
      folder,
    };
  });
  return [...linked, ...rest];
}
