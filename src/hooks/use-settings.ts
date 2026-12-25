import { useCallback } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useTauriEvent } from "@/hooks/use-tauri-event";
import { getSettings, onSettingsChanged } from "@/lib/tauri";

/** Follows changes made in any window. */
export function useSettings() {
  const queryClient = useQueryClient();

  useTauriEvent(
    useCallback(
      () =>
        onSettingsChanged((settings) => {
          queryClient.setQueryData(["settings"], settings);
        }),
      [queryClient],
    ),
  );

  return useQuery({ queryKey: ["settings"], queryFn: getSettings });
}
