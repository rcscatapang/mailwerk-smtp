import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { getAgentAccess, type AgentAccess } from "@/lib/tauri";

const QUERY_KEY = ["agent-access"];

/** The data is `null` while agent access is off. */
export function useAgentAccess() {
  return useQuery({ queryKey: QUERY_KEY, queryFn: getAgentAccess });
}

/** Runs one of the commands that change agent access, and shows the result. */
export function useAgentAccessChange<T = void>(
  change: (input: T) => Promise<AgentAccess | null>,
) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: change,
    onSuccess: (next) => queryClient.setQueryData(QUERY_KEY, next),
    // Turning access off disconnects agents even when it cannot be saved.
    onError: () => queryClient.invalidateQueries({ queryKey: QUERY_KEY }),
  });
}
