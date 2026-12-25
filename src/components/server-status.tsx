import { useQuery } from "@tanstack/react-query";
import { getServerState, type ServerState } from "@/lib/tauri";

function problemText(state: Exclude<ServerState, { status: "listening" }>) {
  if (state.status === "portTaken") {
    return `Not catching mail: another app is using port ${state.port}. Quit that app, then quit Mailwerk from the menubar and open it again.`;
  }
  return `Not catching mail: port ${state.port} could not be opened (${state.reason}).`;
}

export function ServerStatus() {
  const server = useQuery({
    queryKey: ["server-state"],
    queryFn: getServerState,
  });

  if (!server.data) return null;
  if (server.data.status === "listening") {
    return (
      <p className="text-sm text-muted-foreground">
        Listening on 127.0.0.1:{server.data.port}
      </p>
    );
  }
  return (
    <p role="alert" className="text-sm text-destructive">
      {problemText(server.data)}
    </p>
  );
}
