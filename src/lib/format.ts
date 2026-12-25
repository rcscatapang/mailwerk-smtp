const time = new Intl.DateTimeFormat(undefined, { timeStyle: "short" });
const day = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
});
const full = new Intl.DateTimeFormat(undefined, {
  dateStyle: "medium",
  timeStyle: "medium",
});

export function formatFullTime(iso: string): string {
  return full.format(new Date(iso));
}

/** The time for today's mail, and the date for older mail. */
export function formatShortTime(iso: string): string {
  const date = new Date(iso);
  const isToday = date.toDateString() === new Date().toDateString();
  return isToday ? time.format(date) : day.format(date);
}

export function subjectText(subject: string | null): string {
  return subject?.trim() || "(no subject)";
}
