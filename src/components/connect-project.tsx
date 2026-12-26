import { useId, useState } from "react";
import { useMutation } from "@tanstack/react-query";
import { ChevronDown } from "lucide-react";
import { CheckSwap } from "@/components/check-swap";
import { CopyBlock } from "@/components/copy-block";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useJustDone } from "@/hooks/use-just-done";
import { useServerState } from "@/hooks/use-server-state";
import { useStoredState } from "@/hooks/use-stored-state";
import { getStack, isStackId, STACK_IDS, type StackId } from "@/lib/stacks";
import { sendTestEmail } from "@/lib/tauri";

/** The mail settings for a project's stack, and a button that tests the server. */
export function ConnectProject() {
  const id = useId();
  const stackFieldId = useId();
  const server = useServerState();
  const [stackId, setStackId] = useStoredState<StackId>(
    "stack",
    "laravel",
    isStackId,
  );
  const [project, setProject] = useState("");
  const test = useMutation({ mutationFn: sendTestEmail });
  const justSent = useJustDone(test.isSuccess, test.submittedAt);
  if (!server) return null;

  const stack = getStack(stackId);

  return (
    <div className="space-y-4 text-sm">
      <div className="space-y-1.5">
        <label htmlFor={stackFieldId} className="block">
          Stack
        </label>
        <div className="relative">
          <select
            id={stackFieldId}
            value={stackId}
            onChange={(event) => setStackId(event.target.value as StackId)}
            className="h-7 w-full appearance-none rounded-md border border-input bg-transparent pr-8 pl-2.5 text-sm shadow-xs transition-[color,box-shadow] outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 dark:bg-input/30"
          >
            {STACK_IDS.map((id) => (
              <option key={id} value={id}>
                {getStack(id).label}
              </option>
            ))}
          </select>
          <ChevronDown
            aria-hidden
            className="pointer-events-none absolute top-1.5 right-2.5 size-4 text-muted-foreground"
          />
        </div>
      </div>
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
      {stack.note && <p className="text-muted-foreground">{stack.note}</p>}
      {stack
        .steps(project.trim() || "my-project", server.port)
        .map(({ instruction, snippet }) => (
          <div key={instruction} className="space-y-1.5">
            <p>{instruction}</p>
            <CopyBlock text={snippet} />
          </div>
        ))}
      <div className="flex flex-wrap items-center gap-3">
        <Button
          variant="outline"
          disabled={server.status !== "listening" || test.isPending}
          onClick={() => test.mutate()}
        >
          <CheckSwap done={justSent}>Send test email</CheckSwap>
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
