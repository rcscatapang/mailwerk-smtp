import { useId } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { PortForm } from "@/components/port-form";
import { Button } from "@/components/ui/button";
import { useServerState } from "@/hooks/use-server-state";
import { serverProblem } from "@/lib/server-problem";
import { changePort } from "@/lib/tauri";
import { cn } from "@/lib/utils";

/** One line, for the bottom of the sidebar. */
export function ServerStatus() {
  const state = useServerState();
  if (!state) return null;
  const isListening = state.status === "listening";
  return (
    <p
      className="flex min-w-0 items-center gap-1.5"
      title={isListening ? `Listening on 127.0.0.1:${state.port}` : undefined}
    >
      <span
        aria-hidden
        className={cn(
          "size-1.5 shrink-0 rounded-full",
          isListening ? "bg-emerald-500" : "bg-destructive",
        )}
      />
      <span className="truncate">
        {isListening ? `Listening on ${state.port}` : "Not catching mail"}
      </span>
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
    <section
      data-tauri-drag-region="deep"
      className="space-y-3 bg-destructive/8 p-4"
    >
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
          <PortForm id={portId} server={state} />
        </div>
      </div>
      {retry.isSuccess && (
        <p role="status" className="text-sm text-muted-foreground">
          Tried again. Port {state.port} still cannot be used.
        </p>
      )}
      {retry.isError && (
        <p role="alert" className="text-sm text-destructive">
          {String(retry.error)}
        </p>
      )}
    </section>
  );
}
