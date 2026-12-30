const TIME: Intl.DateTimeFormatOptions = { timeStyle: "short" };
const DAY: Intl.DateTimeFormatOptions = { month: "short", day: "numeric" };
const DAY_AND_YEAR: Intl.DateTimeFormatOptions = { ...DAY, year: "numeric" };
const FULL: Intl.DateTimeFormatOptions = {
  dateStyle: "medium",
  timeStyle: "medium",
};

const compact = new Intl.NumberFormat(undefined, {
  notation: "compact",
  maximumFractionDigits: 0,
});

/**
 * Reads the time zone of the computer each time. A shared `Intl.DateTimeFormat`
 * would keep the zone that the app started in.
 */
function format(date: Date, options: Intl.DateTimeFormatOptions): string {
  return date.toLocaleString(undefined, options);
}

export function formatFullTime(iso: string): string {
  return format(new Date(iso), FULL);
}

/** The time for today's mail, and the date for older mail. Names another year. */
export function formatShortTime(iso: string): string {
  const date = new Date(iso);
  const now = new Date();
  if (date.toDateString() === now.toDateString()) return format(date, TIME);
  if (date.getFullYear() === now.getFullYear()) return format(date, DAY);
  return format(date, DAY_AND_YEAR);
}

/** Short enough for the sidebar, such as "12K". Exact below 10,000. */
export function formatCount(count: number): string {
  return count < 10_000 ? count.toLocaleString() : compact.format(count);
}

export function subjectText(subject: string | null): string {
  return subject?.trim() || "(no subject)";
}

export function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} bytes`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}
