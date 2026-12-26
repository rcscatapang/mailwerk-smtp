import { useId } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { PortForm } from "@/components/port-form";
import { Button } from "@/components/ui/button";
import { useServerState } from "@/hooks/use-server-state";
import { serverProblem } from "@/lib/server-problem";
import { changePort } from "@/lib/tauri";

/** One line, for the bottom of the sidebar. */
export function ServerStatus() {
  const state = useServerState();
  if (!state) return null;
  return (
    <p className="truncate">
      {state.status === "listening"
        ? `Listening on port ${state.port}`
        : "Not catching mail"}
    </p>
  );
}

/** What went wrong and how to fix it, for a server that is not listening. */
export function ServerProblem() {
  const portId = useId();
  const queryClient = useQueryClient();
  const state = useServerState();

  const retry = useMutation({
    mutationFn: changePort,
    onSuccess: (next) => queryClient.setQueryData(["server-state"], next),
  });

  if (!state) return null;

  const problem = serverProblem(state);
  if (!problem) return null;

  return (
    <section className="space-y-3 border-b border-destructive/50 bg-destructive/5 p-4">
      <p role="alert" className="text-sm">
        <strong className="font-medium">Not catching mail.</strong> {problem}{" "}
        {state.status === "portTaken" &&
          "Quit that app and try again, or use another port."}
      </p>
      <div className="flex flex-wrap items-start gap-4">
        <Button
          disabled={retry.isPending}
          onClick={() => retry.mutate(state.port)}
        >
          Try again
        </Button>
        <div className="flex items-start gap-2">
          <label htmlFor={portId} className="text-sm leading-7">
            Port
          </label>
          <PortForm id={portId} port={state.port} />
        </div>
      </div>
      {retry.isError && (
        <p role="alert" className="text-sm text-destructive">
          {String(retry.error)}
        </p>
      )}
    </section>
  );
}
