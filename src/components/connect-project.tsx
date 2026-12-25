import { useId, useState } from "react";
import { useMutation } from "@tanstack/react-query";
import { CopyButton } from "@/components/copy-button";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useServerState } from "@/hooks/use-server-state";
import { envLines } from "@/lib/env-lines";
import { sendTestEmail } from "@/lib/tauri";

/** The `.env` lines for a project, and a button that tests the server. */
export function ConnectProject() {
  const id = useId();
  const server = useServerState();
  const [project, setProject] = useState("");
  const test = useMutation({ mutationFn: sendTestEmail });
  if (!server) return null;

  const lines = envLines(project, server.port);

  return (
    <div className="space-y-4 text-sm">
      <div className="space-y-1.5">
        <label htmlFor={id} className="block">
          Project name
        </label>
        <Input
          id={id}
          value={project}
          placeholder="my-project"
          maxLength={100}
          spellCheck={false}
          autoComplete="off"
          onChange={(event) => setProject(event.target.value)}
        />
        <p className="text-muted-foreground">
          The mailbox gets this name when the first message arrives.
        </p>
      </div>
      <div className="space-y-1.5">
        <p>Paste these lines into the project's .env file:</p>
        <div className="relative">
          <pre className="overflow-x-auto rounded-md border bg-muted/40 p-3 pr-20 font-mono text-xs select-text">
            {lines}
          </pre>
          <CopyButton text={lines} className="absolute top-2 right-2" />
        </div>
      </div>
      <div className="flex flex-wrap items-center gap-3">
        <Button
          variant="outline"
          size="sm"
          disabled={server.status !== "listening" || test.isPending}
          onClick={() => test.mutate()}
        >
          Send test email
        </Button>
        {test.isSuccess && (
          <p role="status" className="text-muted-foreground">
            Sent. It is in the Test mailbox.
          </p>
        )}
        {test.isError && (
          <p role="alert" className="text-destructive">
            {String(test.error)}
          </p>
        )}
      </div>
    </div>
  );
}
