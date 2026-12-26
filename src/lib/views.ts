/** The views of a message, in order. `menu.rs` has the same IDs and keys. */
export const VIEWS = [
  { id: "preview", label: "Preview", shortcut: "1" },
  { id: "text", label: "Text", shortcut: "2" },
  { id: "html", label: "HTML", shortcut: "3" },
  { id: "headers", label: "Headers", shortcut: "4" },
  { id: "raw", label: "Raw", shortcut: "5" },
  { id: "links", label: "Links", shortcut: "6" },
  { id: "smtp", label: "SMTP", shortcut: "7" },
] as const;

export type View = (typeof VIEWS)[number]["id"];
