// Typed wrapper around Tauri's `invoke`.
//
// The Rust command surface is the app's entire API; every command gets a typed
// function here so components never call `invoke` with raw strings.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface Settings {
  autostart_enabled: boolean;
}

export function getSettings(): Promise<Settings> {
  return invoke<Settings>("get_settings");
}

export function updateSettings(settings: Settings): Promise<Settings> {
  return invoke<Settings>("update_settings", { settings });
}

export interface Mailbox {
  id: number;
  name: string;
}

export interface MessageSummary {
  id: number;
  mailboxId: number;
  mailbox: string;
  sender: string;
  recipients: string[];
  subject: string | null;
  receivedAt: string;
}

export interface Message extends MessageSummary {
  envelopeFrom: string;
  text: string | null;
}

export type ServerState =
  | { status: "listening"; port: number }
  | { status: "portTaken"; port: number; app: string | null }
  | { status: "failed"; port: number; reason: string };

export function listMailboxes(): Promise<Mailbox[]> {
  return invoke<Mailbox[]>("list_mailboxes");
}

/** `null` lists every mailbox. */
export function listMessages(
  mailboxId: number | null,
): Promise<MessageSummary[]> {
  return invoke<MessageSummary[]>("list_messages", { mailboxId });
}

/** Resolves to `null` when the message is gone. */
export function openMessage(id: number): Promise<Message | null> {
  return invoke<Message | null>("open_message", { id });
}

export function getServerState(): Promise<ServerState> {
  return invoke<ServerState>("get_server_state");
}

/** Also retries a port that was taken, when given the same one. */
export function changePort(port: number): Promise<ServerState> {
  return invoke<ServerState>("change_port", { port });
}

export function onServerStateChanged(
  handler: (state: ServerState) => void,
): Promise<UnlistenFn> {
  return listen<ServerState>("server-state-changed", (event) =>
    handler(event.payload),
  );
}

export function onMessageStored(handler: () => void): Promise<UnlistenFn> {
  return listen("message-stored", handler);
}
