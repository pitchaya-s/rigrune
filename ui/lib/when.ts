const time: Intl.DateTimeFormatOptions = {
  hour: "numeric",
  minute: "2-digit",
};

/** A moment inside a sentence: "today, 6:52 PM" or "Dec 20, 6:52 PM". */
export function when(seconds: number, now = new Date()) {
  const date = new Date(seconds * 1000);
  const midnight = (d: Date) =>
    Date.UTC(d.getFullYear(), d.getMonth(), d.getDate());
  const days = (midnight(date) - midnight(now)) / 86400000;
  const clock = date.toLocaleTimeString(undefined, time);
  const near = { "-1": "yesterday", "0": "today", "1": "tomorrow" }[days];
  if (near) return near + ", " + clock;
  return date.toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    ...(date.getFullYear() === now.getFullYear() ? {} : { year: "numeric" }),
    ...time,
  });
}
