import type { ReactNode } from "react";
import { CircleCheck } from "lucide-react";
import { CheckSwap } from "@/components/check-swap";
import { CopyBlock } from "@/components/copy-block";
import { Button } from "@/components/ui/button";
import { useAgentAccessChange } from "@/hooks/use-agent-access";
import { useJustDone } from "@/hooks/use-just-done";
import { useServerState } from "@/hooks/use-server-state";
import {
  agentAddress,
  agentHeader,
  claudeCodeCommand,
  CLAUDE_CODE_REMOVE_COMMAND,
} from "@/lib/agent-setup";
import { serverProblem } from "@/lib/server-problem";
import {
  moveAgentPort,
  replaceAgentToken,
  setAgentAccess,
  type AgentAccess,
  type ServerState,
} from "@/lib/tauri";

/** How to connect an agent, or what stops agents from connecting. */
export function AgentSetup({ access }: { access: AgentAccess }) {
  const { server, token } = access;
  if (server.status !== "listening") return <EndpointProblem server={server} />;

  return (
    <div className="space-y-4 text-sm">
      <SetupStep label="To connect Claude Code, run this command once. It covers all your projects:">
        <CopyBlock
          text={claudeCodeCommand(server.port, token)}
          secret={token}
        />
      </SetupStep>
      <SetupStep label="If Claude Code was connected before the port or token changed, run this first:">
        <CopyBlock text={CLAUDE_CODE_REMOVE_COMMAND} />
      </SetupStep>
      <SetupStep label="To connect another agent, add an HTTP MCP server with this address:">
        <CopyBlock text={agentAddress(server.port)} />
      </SetupStep>
      <SetupStep label="Give that agent this header too. It works like a password:">
        <CopyBlock text={agentHeader(token)} secret={token} />
      </SetupStep>
      <ReplaceToken />
    </div>
  );
}

function SetupStep({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="space-y-1.5">
      <p>{label}</p>
      {children}
    </div>
  );
}

function ReplaceToken() {
  const replace = useAgentAccessChange(replaceAgentToken);
  const justReplaced = useJustDone(replace.isSuccess, replace.submittedAt);

  return (
    <div className="space-y-1.5">
      <p>
        If someone else may have seen the token, replace it. Connected agents
        stop working until you connect them again.
      </p>
      <Button
        variant="outline"
        disabled={replace.isPending}
        onClick={() => replace.mutate()}
      >
        <CheckSwap done={justReplaced}>Replace token</CheckSwap>
      </Button>
      {replace.isSuccess && (
        <div
          role="status"
          className="mt-3 flex gap-2.5 rounded-lg border border-green-700/40 bg-green-700/5 p-4 dark:border-green-400/40 dark:bg-green-400/5"
        >
          <CircleCheck
            aria-hidden
            className="mt-0.5 size-4 shrink-0 text-green-700 dark:text-green-400"
          />
          <p>
            <strong className="font-semibold">Token replaced.</strong> The old one
            no longer works. For Claude Code, run the remove command above, then
            the connect command. Give other agents the new header.
          </p>
        </div>
      )}
      {replace.isError && (
        <p role="alert" className="text-destructive">
          {String(replace.error)}
        </p>
      )}
    </div>
  );
}

function EndpointProblem({ server }: { server: ServerState }) {
  const mailServer = useServerState();
  const retry = useAgentAccessChange(() => setAgentAccess(true));
  const move = useAgentAccessChange(moveAgentPort);
  const isPending = retry.isPending || move.isPending;
  const error = retry.error ?? move.error;
  const isMailPort =
    mailServer?.status === "listening" && mailServer.port === server.port;

  return (
    <section className="space-y-3 rounded-lg border border-destructive/50 bg-destructive/5 p-4 text-sm">
      <p role="alert">
        <strong className="font-semibold">Agents cannot connect.</strong>{" "}
        {isMailPort
          ? `Mailwerk receives mail on port ${server.port}. Use another port for agents.`
          : serverProblem(server)}{" "}
        {!isMailPort &&
          server.status === "portTaken" &&
          "Quit that app and try again, or use another port."}
      </p>
      <div className="flex flex-wrap items-center gap-2">
        {!isMailPort && (
          <Button
            disabled={isPending}
            onClick={() => {
              move.reset();
              retry.mutate();
            }}
          >
            Try again
          </Button>
        )}
        <Button
          variant={isMailPort ? "default" : "outline"}
          disabled={isPending}
          onClick={() => {
            retry.reset();
            move.mutate();
          }}
        >
          Use another port
        </Button>
        {(retry.isSuccess || move.isSuccess) && (
          <p role="status" className="text-muted-foreground">
            Tried again. Port {server.port} still cannot be used.
          </p>
        )}
      </div>
      {error != null && (
        <p role="alert" className="text-destructive">
          {String(error)}
        </p>
      )}
    </section>
  );
}
