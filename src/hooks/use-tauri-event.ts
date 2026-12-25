import { useEffect } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";

/** `subscribe` must keep its identity between renders. */
export function useTauriEvent(subscribe: () => Promise<UnlistenFn>) {
  useEffect(() => {
    const unlisten = subscribe();
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [subscribe]);
}
