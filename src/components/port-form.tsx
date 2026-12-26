import { useMutation, useQueryClient } from "@tanstack/react-query";
import { NumberForm } from "@/components/number-form";
import { useJustDone } from "@/hooks/use-just-done";
import { serverProblem } from "@/lib/server-problem";
import { changePort } from "@/lib/tauri";

/** The caller labels the field with `id`. */
export function PortForm({ id, port }: { id: string; port: number }) {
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
      key={port}
      id={id}
      buttonLabel="Use this port"
      initial={port}
      min={1024}
      max={65535}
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
