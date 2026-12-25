import { useCallback } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useTauriEvent } from "@/hooks/use-tauri-event";
import { getServerState, onServerStateChanged } from "@/lib/tauri";

export function useServerState() {
  const queryClient = useQueryClient();

  useTauriEvent(
    useCallback(
      () =>
        onServerStateChanged((state) => {
          queryClient.setQueryData(["server-state"], state);
        }),
      [queryClient],
    ),
  );

  return useQuery({ queryKey: ["server-state"], queryFn: getServerState }).data;
}
