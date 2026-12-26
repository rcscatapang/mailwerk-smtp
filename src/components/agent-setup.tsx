import type { ReactNode } from "react";
import { CopyBlock } from "@/components/copy-block";
import { Button } from "@/components/ui/button";
import { useAgentAccessChange } from "@/hooks/use-agent-access";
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
        Replace token
      </Button>
      {replace.isSuccess && (
        <p role="status" className="text-muted-foreground">
          Replaced. Connect your agents again with the commands above.
        </p>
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
        <strong className="font-medium">Agents cannot connect.</strong>{" "}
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
