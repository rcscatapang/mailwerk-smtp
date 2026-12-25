/** Quotes a value only when Laravel's `.env` parser needs it. */
function envValue(value: string): string {
  if (/^[\w.@-]+$/.test(value)) return value;
  return `"${value.replace(/[\\"$]/g, "\\$&")}"`;
}

/** The `.env` lines that send a Laravel project's mail to Mailwerk. */
export function envLines(project: string, port: number): string {
  return [
    "MAIL_MAILER=smtp",
    "MAIL_HOST=127.0.0.1",
    `MAIL_PORT=${port}`,
    `MAIL_USERNAME=${envValue(project.trim() || "my-project")}`,
    "MAIL_PASSWORD=null",
  ].join("\n");
}
