import { Menu } from "@tauri-apps/api/menu";
import { deleteMessage, setRead, type MessageSummary } from "@/lib/tauri";

/** Opens a native menu at the pointer. */
export async function showMessageMenu(
  { id, isRead }: MessageSummary,
  onSave: (id: number) => void,
): Promise<void> {
  const menu = await Menu.new({
    items: [
      {
        text: isRead ? "Mark as Unread" : "Mark as Read",
        action: () => void setRead(id, !isRead),
      },
      { text: "Save as .eml…", action: () => onSave(id) },
      { item: "Separator" },
      { text: "Delete", action: () => void deleteMessage(id) },
    ],
  });
  await menu.popup();
}
