import { useSyncExternalStore } from "react";

/** A value outside of components. One that reads it with the hook draws again
 * when it changes. React keeps what it drew before for anything else. */
export function shared<T>(value: T) {
  const all = new Set<() => void>();
  const subscribe = (draw: () => void) => {
    all.add(draw);
    return () => void all.delete(draw);
  };
  const get = () => value;
  return {
    get,
    set(next: T) {
      value = next;
      all.forEach((draw) => draw());
    },
    useValue: () => useSyncExternalStore(subscribe, get),
  };
}
