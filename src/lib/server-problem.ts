import type { ServerState } from "@/lib/tauri";

/** Why the server is not listening, or `null` when it is. */
export function serverProblem(state: ServerState): string | null {
  switch (state.status) {
    case "listening":
      return null;
    case "portTaken":
      return `Port ${state.port} is in use by ${state.app ?? "another app"}.`;
    case "failed":
      return `Port ${state.port} could not be opened: ${state.reason}.`;
  }
}
