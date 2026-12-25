import { useMutation, useQueryClient } from "@tanstack/react-query";
import { NumberForm } from "@/components/number-form";
import { serverProblem } from "@/lib/server-problem";
import { changePort } from "@/lib/tauri";

export function PortForm({ port }: { port: number }) {
  const queryClient = useQueryClient();
  const change = useMutation({
    mutationFn: changePort,
    onSuccess: (state) => {
      if (state.status === "listening") {
        queryClient.setQueryData(["server-state"], state);
      }
    },
  });

  return (
    <NumberForm
      label="Port"
      buttonLabel="Use this port"
      initial={port}
      min={1024}
      max={65535}
      isPending={change.isPending}
      problem={
        change.isError
          ? String(change.error)
          : change.data && serverProblem(change.data)
      }
      onSubmit={change.mutate}
    />
  );
}
