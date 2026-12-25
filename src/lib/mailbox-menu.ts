import { Menu } from "@tauri-apps/api/menu";
import {
  clearMailbox,
  deleteMailbox,
  setMuted,
  type Mailbox,
} from "@/lib/tauri";

/** Opens a native menu at the pointer. */
export async function showMailboxMenu(mailbox: Mailbox): Promise<void> {
  const menu = await Menu.new({
    items: [
      {
        text: mailbox.muted ? "Unmute Notifications" : "Mute Notifications",
        action: () => void setMuted(mailbox.id, !mailbox.muted),
      },
      { item: "Separator" },
      {
        text: "Delete All Messages…",
        action: () => void clearMailbox(mailbox.id),
      },
      {
        text: "Delete Mailbox…",
        action: () => void deleteMailbox(mailbox.id),
      },
    ],
  });
  await menu.popup();
}
