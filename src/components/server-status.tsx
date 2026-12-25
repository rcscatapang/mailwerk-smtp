import { useMutation, useQueryClient } from "@tanstack/react-query";
import { PortForm } from "@/components/port-form";
import { Button } from "@/components/ui/button";
import { useServerState } from "@/hooks/use-server-state";
import { serverProblem } from "@/lib/server-problem";
import { changePort } from "@/lib/tauri";

export function ServerStatus() {
  const queryClient = useQueryClient();
  const state = useServerState();

  const retry = useMutation({
    mutationFn: changePort,
    onSuccess: (next) => queryClient.setQueryData(["server-state"], next),
  });

  if (!state) return null;

  const problem = serverProblem(state);
  if (!problem) {
    return (
      <p className="text-sm text-muted-foreground">
        Listening on 127.0.0.1:{state.port}
      </p>
    );
  }

  return (
    <section className="space-y-3 rounded-md border border-destructive/50 p-4">
      <p role="alert" className="text-sm">
        <strong className="font-medium">Not catching mail.</strong> {problem}{" "}
        {state.status === "portTaken" && "Quit that app and try again, or use another port."}
      </p>
      <div className="flex flex-wrap items-start gap-4">
        <Button
          size="sm"
          disabled={retry.isPending}
          onClick={() => retry.mutate(state.port)}
        >
          Try again
        </Button>
        <PortForm port={state.port} />
      </div>
      {retry.isError && (
        <p role="alert" className="text-sm text-destructive">
          {String(retry.error)}
        </p>
      )}
    </section>
  );
}
