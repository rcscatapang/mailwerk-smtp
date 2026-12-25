import { useEffect } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { getServerState, onServerStateChanged } from "@/lib/tauri";

export function useServerState() {
  const queryClient = useQueryClient();

  useEffect(() => {
    const unlisten = onServerStateChanged((state) => {
      queryClient.setQueryData(["server-state"], state);
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [queryClient]);

  return useQuery({ queryKey: ["server-state"], queryFn: getServerState }).data;
}
