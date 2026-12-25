import { useState, type FormEvent } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { serverProblem } from "@/lib/server-problem";
import { changePort } from "@/lib/tauri";

export function PortForm({ port }: { port: number }) {
  const queryClient = useQueryClient();
  const [value, setValue] = useState(String(port));

  const change = useMutation({
    mutationFn: changePort,
    onSuccess: (state) => {
      if (state.status === "listening") {
        queryClient.setQueryData(["server-state"], state);
      }
    },
  });

  const problem = change.isError
    ? String(change.error)
    : change.data && serverProblem(change.data);

  function submit(event: FormEvent) {
    event.preventDefault();
    change.mutate(Number(value));
  }

  return (
    <form onSubmit={submit} className="space-y-2">
      <div className="flex items-center gap-2">
        <label htmlFor="port" className="text-sm">
          Port
        </label>
        <Input
          id="port"
          type="number"
          required
          min={1024}
          max={65535}
          value={value}
          onChange={(event) => setValue(event.target.value)}
          className="w-28"
        />
        <Button
          type="submit"
          size="sm"
          variant="outline"
          disabled={change.isPending}
        >
          Use this port
        </Button>
      </div>
      {problem && (
        <p role="alert" className="text-sm text-destructive">
          {problem}
        </p>
      )}
    </form>
  );
}
