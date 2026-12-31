import { call, hostKey, type Machine } from "../../lib/hosts";

export type Model = { id: string; name?: string | null };

// Some harnesses take seconds to say which models they have.
const lists = new Map<string, Promise<Model[]>>();

/** The models that a harness offers on a machine. */
export function modelsOf(machine: Machine, harness: string) {
  const key = hostKey(machine) + harness;
  let list = lists.get(key);
  if (!list) {
    list = call<{ models: Model[] }>(machine, {
      action: "models",
      harness,
    }).then(({ models }) => models);
    // It can work the next time.
    list.catch(() => lists.delete(key));
    lists.set(key, list);
  }
  return list;
}

/** Those that have every word that someone typed. */
export function matching(models: Model[], typed: string) {
  const words = typed.toLowerCase().split(/\s+/).filter(Boolean);
  return models.filter(({ id, name }) => {
    const text = `${id} ${name ?? ""}`.toLowerCase();
    return words.every((word) => text.includes(word));
  });
}
