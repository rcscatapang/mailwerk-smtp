import { IS_WINDOWS } from "@/lib/platform";

/** The address that agents connect to. */
export function agentAddress(port: number): string {
  return `http://127.0.0.1:${port}/mcp`;
}

/** The header that every agent request needs. */
export function agentHeader(token: string): string {
  return `Authorization: Bearer ${token}`;
}

/**
 * Connects Claude Code. The user scope covers every project and keeps the token
 * out of project files.
 */
export function claudeCodeCommand(port: number, token: string): string {
  // PowerShell and Command Prompt break a line in different ways.
  const separator = IS_WINDOWS ? " " : " \\\n  ";
  return [
    "claude mcp add --transport http --scope user mailwerk",
    agentAddress(port),
    `--header "${agentHeader(token)}"`,
  ].join(separator);
}

export const CLAUDE_CODE_REMOVE_COMMAND =
  "claude mcp remove --scope user mailwerk";
