import { IS_WINDOWS } from "@/lib/platform";
import { VIEWS } from "@/lib/views";

function keys(mac: string, windows: string): string {
  return IS_WINDOWS ? windows : mac;
}

/** `menu.rs` sets the keys of the items in the menu bar. */
export const KEYS = {
  previousMessage: keys("⌃⌘↑", "Ctrl+↑"),
  nextMessage: keys("⌃⌘↓", "Ctrl+↓"),
  toggleRead: keys("⇧⌘U", "Ctrl+Shift+U"),
  toggleDetails: keys("⌘I", "Ctrl+I"),
  saveMessage: keys("⌘S", "Ctrl+S"),
  deleteMessage: keys("⌫", "Delete"),
  previousMailbox: keys("⌥⌘↑", "Alt+↑"),
  nextMailbox: keys("⌥⌘↓", "Alt+↓"),
  markAllRead: keys("⌥⌘U", "Ctrl+Shift+A"),
  search: keys("⌘F", "Ctrl+F"),
  previewWidth: keys("⇧⌘M", "Ctrl+Shift+M"),
  previewScheme: keys("⇧⌘D", "Ctrl+Shift+D"),
  largerText: keys("⌘=", "Ctrl+="),
  smallerText: keys("⌘-", "Ctrl+-"),
  normalText: keys("⌘0", "Ctrl+0"),
  settings: keys("⌘,", "Ctrl+,"),
};

export function viewKeys(view: (typeof VIEWS)[number]): string {
  return keys(`⌘${view.shortcut}`, `Ctrl+${view.shortcut}`);
}

const FIRST_VIEW = VIEWS[0];
const LAST_VIEW = VIEWS[VIEWS.length - 1];

interface ShortcutGroup {
  title: string;
  shortcuts: { label: string; keys: string[] }[];
}

/** What Settings lists. */
export const SHORTCUT_GROUPS: ShortcutGroup[] = [
  {
    title: "Messages",
    shortcuts: [
      { label: "Previous or next message", keys: ["↑", "↓"] },
      {
        label: "Previous or next message, after a click in the email",
        keys: [KEYS.previousMessage, KEYS.nextMessage],
      },
      { label: "Newest or oldest message", keys: ["Home", "End"] },
      { label: "Mark as read or unread", keys: [KEYS.toggleRead] },
      { label: "Show or hide details", keys: [KEYS.toggleDetails] },
      { label: "Save as .eml", keys: [KEYS.saveMessage] },
      { label: "Delete message", keys: [KEYS.deleteMessage] },
    ],
  },
  {
    title: "Mailboxes",
    shortcuts: [
      {
        label: "Previous or next mailbox",
        keys: [KEYS.previousMailbox, KEYS.nextMailbox],
      },
      { label: "Mark all as read", keys: [KEYS.markAllRead] },
      { label: "Search messages", keys: [KEYS.search] },
    ],
  },
  {
    title: "View",
    shortcuts: [
      {
        label: `Views, from ${FIRST_VIEW.label} to ${LAST_VIEW.label}`,
        // The keys of every view, with "Ctrl+", do not fit beside the label.
        keys: (IS_WINDOWS ? [FIRST_VIEW, LAST_VIEW] : VIEWS).map(viewKeys),
      },
      {
        label: "Switch between desktop and mobile width",
        keys: [KEYS.previewWidth],
      },
      {
        label: "Turn dark mode on or off in the preview",
        keys: [KEYS.previewScheme],
      },
      {
        label: "Larger or smaller text",
        keys: [KEYS.largerText, KEYS.smallerText],
      },
      { label: "Normal text", keys: [KEYS.normalText] },
    ],
  },
  {
    title: "Settings",
    shortcuts: [
      { label: "Open Settings", keys: [KEYS.settings] },
      { label: "Back to mail", keys: ["Esc"] },
    ],
  },
];
