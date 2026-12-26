import { useCallback, useEffect, useRef } from "react";
import { useTauriEvent } from "@/hooks/use-tauri-event";
import { onMenuCommand, type MenuCommand } from "@/lib/tauri";

/** Handles items of the menu bar, chosen there or by their shortcut. */
export function useMenuCommands(
  handlers: Partial<Record<MenuCommand, () => void>>,
) {
  const latest = useRef(handlers);
  useEffect(() => {
    latest.current = handlers;
  });
  useTauriEvent(
    useCallback(
      () => onMenuCommand((command) => latest.current[command]?.()),
      [],
    ),
  );
}
