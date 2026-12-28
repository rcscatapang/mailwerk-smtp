import { VIEWS } from "@/lib/views";

interface ShortcutGroup {
  title: string;
  shortcuts: { label: string; keys: string[] }[];
}

/** What Settings lists. `menu.rs` sets the keys of the items in the menu bar. */
export const SHORTCUT_GROUPS: ShortcutGroup[] = [
  {
    title: "Messages",
    shortcuts: [
      { label: "Previous or next message", keys: ["↑", "↓"] },
      {
        label: "Previous or next message, after a click in the email",
        keys: ["⌃⌘↑", "⌃⌘↓"],
      },
      { label: "Newest or oldest message", keys: ["Home", "End"] },
      { label: "Mark as read or unread", keys: ["⇧⌘U"] },
      { label: "Show or hide details", keys: ["⌘I"] },
      { label: "Save as .eml", keys: ["⌘S"] },
      { label: "Delete message", keys: ["⌫"] },
    ],
  },
  {
    title: "Mailboxes",
    shortcuts: [
      { label: "Previous or next mailbox", keys: ["⌥⌘↑", "⌥⌘↓"] },
      { label: "Mark all as read", keys: ["⌥⌘U"] },
      { label: "Search messages", keys: ["⌘F"] },
    ],
  },
  {
    title: "View",
    shortcuts: [
      {
        label: `Views, from ${VIEWS[0].label} to ${VIEWS[VIEWS.length - 1].label}`,
        keys: VIEWS.map(({ shortcut }) => `⌘${shortcut}`),
      },
      { label: "Switch between desktop and mobile width", keys: ["⇧⌘M"] },
      { label: "Turn dark mode on or off in the preview", keys: ["⇧⌘D"] },
      { label: "Larger or smaller text", keys: ["⌘=", "⌘-"] },
      { label: "Normal text", keys: ["⌘0"] },
    ],
  },
  {
    title: "Settings",
    shortcuts: [
      { label: "Open Settings", keys: ["⌘,"] },
      { label: "Back to mail", keys: ["Esc"] },
    ],
  },
];
