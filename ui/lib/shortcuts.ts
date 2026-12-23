const mac = /Mac/.test(navigator.userAgent);

/** A shortcut as this system writes it: Ctrl K, or ⌘K on a Mac. */
export const shortcut = (key: string) => (mac ? `⌘${key}` : `Ctrl ${key}`);

// Mac keyboards need Fn for F5.
export const rescanKey = mac ? "⌘R" : "F5";
export const isRescan = (e: KeyboardEvent) =>
  e.key === "F5" || (mac && e.metaKey && !e.shiftKey && e.key === "r");
