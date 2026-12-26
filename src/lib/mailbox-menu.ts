import { Menu } from "@tauri-apps/api/menu";
import {
  clearMailbox,
  deleteMailbox,
  setMuted,
  type Mailbox,
  type RunAction,
} from "@/lib/tauri";

/** Opens a native menu at the pointer. */
export async function showMailboxMenu(
  mailbox: Mailbox,
  run: RunAction,
): Promise<void> {
  const menu = await Menu.new({
    items: [
      {
        text: mailbox.muted ? "Unmute Notifications" : "Mute Notifications",
        action: () => run(() => setMuted(mailbox.id, !mailbox.muted)),
      },
      { item: "Separator" },
      {
        text: "Delete All Messages…",
        action: () => run(() => clearMailbox(mailbox.id)),
      },
      {
        text: "Delete Mailbox…",
        action: () => run(() => deleteMailbox(mailbox.id)),
      },
    ],
  });
  await menu.popup();
}
