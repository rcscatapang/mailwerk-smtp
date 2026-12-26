import { useMutation, useQueryClient } from "@tanstack/react-query";
import { NumberForm } from "@/components/number-form";
import { useJustDone } from "@/hooks/use-just-done";
import { serverProblem } from "@/lib/server-problem";
import { changePort, type ServerState } from "@/lib/tauri";

/** The caller labels the field with `id`. */
export function PortForm({ id, server }: { id: string; server: ServerState }) {
  const queryClient = useQueryClient();
  const change = useMutation({
    mutationFn: changePort,
    onSuccess: (state) => {
      if (state.status === "listening") {
        queryClient.setQueryData(["server-state"], state);
      }
    },
  });

  const justSaved = useJustDone(
    change.data?.status === "listening",
    change.submittedAt,
  );

  return (
    <NumberForm
      key={server.port}
      id={id}
      buttonLabel="Use this port"
      initial={server.port}
      min={1024}
      max={65535}
      canRetry={server.status !== "listening"}
      isPending={change.isPending}
      justSaved={justSaved}
      problem={
        change.isError
          ? String(change.error)
          : change.data && serverProblem(change.data)
      }
      onSubmit={change.mutate}
    />
  );
}
