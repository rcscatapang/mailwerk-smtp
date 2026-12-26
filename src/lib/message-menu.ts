import { Menu } from "@tauri-apps/api/menu";
import {
  deleteMessage,
  setRead,
  type MessageSummary,
  type RunAction,
} from "@/lib/tauri";

/** Opens a native menu at the pointer. */
export async function showMessageMenu(
  { id, isRead }: MessageSummary,
  run: RunAction,
  onSave: (id: number) => void,
): Promise<void> {
  const menu = await Menu.new({
    items: [
      {
        text: isRead ? "Mark as Unread" : "Mark as Read",
        action: () => run(() => setRead(id, !isRead)),
      },
      { text: "Save as .eml…", action: () => onSave(id) },
      { item: "Separator" },
      { text: "Delete", action: () => run(() => deleteMessage(id)) },
    ],
  });
  await menu.popup();
}
