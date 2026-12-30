import { shared } from "./shared";

const now = shared(new Date());
setInterval(() => now.set(new Date()), 600_000);
/** The time for words like "Yesterday", which change while a page is open. */
export const useNow = now.useValue;
