// Typed wrapper around Tauri's `invoke`.
//
// The Rust command surface is the app's entire API; every command gets a typed
// function here so components never call `invoke` with raw strings.

import { getVersion } from "@tauri-apps/api/app";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { View } from "@/lib/views";

/** `system` follows macOS or Windows. */
export type Appearance = "system" | "light" | "dark";

export interface Settings {
  /** Whether previews load images and fonts from the network. */
  remoteContent: boolean;
  /** How many messages each mailbox keeps. */
  messageLimit: number;
  /** Whether new mail shows a notification. */
  notifications: boolean;
  appearance: Appearance;
  /** Whether closing the window removes it instead of hiding it. */
  freeMemoryOnClose: boolean;
}

export function getSettings(): Promise<Settings> {
  return invoke<Settings>("get_settings");
}

/**
 * Asks the user first when a lower limit deletes messages. Resolves to `false`
 * if the user cancels.
 */
export function updateSettings(settings: Settings): Promise<boolean> {
  return invoke("update_settings", { settings });
}

export function onSettingsChanged(
  handler: (settings: Settings) => void,
): Promise<UnlistenFn> {
  return listen<Settings>("settings-changed", (event) =>
    handler(event.payload),
  );
}

/** Sends an email through the server, to the mailbox "test". */
export function sendTestEmail(): Promise<void> {
  return invoke("send_test_email");
}

export function getLaunchAtLogin(): Promise<boolean> {
  return invoke<boolean>("get_launch_at_login");
}

export function setLaunchAtLogin(enabled: boolean): Promise<boolean> {
  return invoke<boolean>("set_launch_at_login", { enabled });
}

/** Also gets an event that was sent while the page was loading. */
async function listenFromStart<T>(
  event: string,
  handler: (payload: T) => void,
): Promise<UnlistenFn> {
  const unlisten = await listen<T>(event, ({ payload }) => handler(payload));
  await invoke("deliver_waiting_event", { event });
  return unlisten;
}

/** The user chose Settings in a menu. */
export function onShowSettings(handler: () => void): Promise<UnlistenFn> {
  return listenFromStart("show-settings", handler);
}

/** The user chose About Mailwerk in the menu bar. */
export function onShowAbout(handler: () => void): Promise<UnlistenFn> {
  return listenFromStart("show-about", handler);
}

export function getAppVersion(): Promise<string> {
  return getVersion();
}

/** The page of an email preview. `preview.rs` lets only `?frame` stay inside. */
export function previewAddress(id: number): string {
  return `${convertFileSrc("", "preview")}${id}/?frame`;
}

/** Runs a change to the stored mail, and shows the error if it fails. */
export type RunAction = (action: () => Promise<void>) => void;

/** The items of the menu bar that the window carries out. */
export type MenuCommand =
  | "search"
  | `view-${View}`
  | "switch-preview-width"
  | "switch-preview-scheme"
  | "larger-text"
  | "smaller-text"
  | "normal-text"
  | "previous-mailbox"
  | "next-mailbox"
  | "mark-all-read"
  | "previous-message"
  | "next-message"
  | "toggle-read"
  | "toggle-details"
  | "save-message"
  /** Only on Windows, where the email passes the key on. */
  | "delete-message";

/** The user chose an item in the menu bar, or pressed its shortcut. */
export function onMenuCommand(
  handler: (command: MenuCommand) => void,
): Promise<UnlistenFn> {
  return listen<MenuCommand>("menu-command", (event) => handler(event.payload));
}

/** The name of the mailbox for mail sent without a username. */
export const NO_PROJECT = "No project";

export interface Mailbox {
  id: number;
  name: string;
  unread: number;
  /** New mail in a muted mailbox shows no notification. */
  muted: boolean;
}

/** What to show: a message in its mailbox, a mailbox, or All mail. */
export interface Place {
  mailboxId: number | null;
  messageId: number | null;
}

/** The user clicked a notification. */
export function onShowMail(
  handler: (place: Place) => void,
): Promise<UnlistenFn> {
  return listenFromStart("show-mail", handler);
}

export function setMuted(mailboxId: number, muted: boolean): Promise<void> {
  return invoke("set_muted", { mailboxId, muted });
}

export interface MessageSummary {
  id: number;
  mailboxId: number;
  mailbox: string;
  sender: string;
  recipients: string[];
  subject: string | null;
  isRead: boolean;
  receivedAt: string;
}

export interface Message extends MessageSummary {
  envelopeFrom: string;
  /** Recipients that the To and Cc headers do not name, such as Bcc. */
  hiddenRecipients: string[];
  messageId: string | null;
  /** The Date header, in ISO 8601. */
  sentAt: string | null;
  /** The To header, with names. */
  to: string[];
  /** The Cc header, with names. */
  cc: string[];
  /** The Reply-To header, with names. */
  replyTo: string[];
  size: number;
  text: string | null;
  html: string | null;
  headers: Header[];
  attachments: Attachment[];
  links: Link[];
  /** The links of the List-Unsubscribe header. "Check links" skips them. */
  unsubscribeLinks: string[];
  checks: Checks;
  /** `null` for mail stored before Mailwerk kept it. */
  conversation: string | null;
}

export interface Checks {
  problems: Problem[];
  unsupportedFeatures: Feature[];
  /** The date of the client data, such as "2026-09-16". */
  supportUpdated: string;
}

export interface Problem {
  /** A note is fine in some emails, or during local development. */
  level: "warning" | "note";
  title: string;
  advice: string;
  /** Empty when the whole message has the problem. */
  examples: string[];
}

/** HTML or CSS that at least one email client does not support. */
export interface Feature {
  title: string;
  /** Its page on caniemail.com. */
  url: string;
  advice: string;
  /** Such as "Gmail" or "Outlook (classic Windows)". */
  unsupported: string[];
}

export interface Link {
  /** Empty when the link has no text. */
  text: string;
  url: string;
}

export type LinkResult =
  | { status: "working"; code: number }
  | { status: "broken"; code: number }
  | { status: "unreachable"; reason: string };

export interface Attachment {
  /** Identifies the part within its message. */
  part: number;
  name: string;
  contentType: string;
  size: number;
}

export interface Header {
  name: string;
  value: string;
}

/** A message that an app tried to send and Mailwerk could not keep. */
export interface FailedSend {
  failedAt: string;
  /** `null` when the app did not log in. */
  username: string | null;
  reason: string;
  conversation: string;
}

/** Newest first. Empty after a restart. */
export function listFailedSends(): Promise<FailedSend[]> {
  return invoke<FailedSend[]>("list_failed_sends");
}

export function clearFailedSends(): Promise<void> {
  return invoke("clear_failed_sends");
}

export function onFailedSendsChanged(handler: () => void): Promise<UnlistenFn> {
  return listen("failed-sends-changed", handler);
}

export type ServerState =
  | { status: "listening"; port: number }
  | { status: "portTaken"; port: number; app: string | null }
  | { status: "failed"; port: number; reason: string };

/** How agents reach the MCP endpoint, and whether it is running. */
export interface AgentAccess {
  server: ServerState;
  token: string;
}

/** Resolves to `null` while agent access is off. */
export function getAgentAccess(): Promise<AgentAccess | null> {
  return invoke<AgentAccess | null>("get_agent_access");
}

/** Also retries a port that was taken, when it is already on. */
export function setAgentAccess(enabled: boolean): Promise<AgentAccess | null> {
  return invoke<AgentAccess | null>("set_agent_access", { enabled });
}

/** Moves the endpoint to a free port. Agents must then be connected again. */
export function moveAgentPort(): Promise<AgentAccess | null> {
  return invoke<AgentAccess | null>("move_agent_port");
}

/** The old token stops working. Agents must then be connected again. */
export function replaceAgentToken(): Promise<AgentAccess | null> {
  return invoke<AgentAccess | null>("replace_agent_token");
}

/** Requests every web link of the message. Other links have no result. */
export function checkLinks(
  id: number,
): Promise<{ url: string; result: LinkResult }[]> {
  return invoke("check_links", { id });
}

/**
 * Asks where to save the message as an `.eml` file. Resolves to `false` if the
 * user cancels.
 */
export function saveMessage(id: number): Promise<boolean> {
  return invoke("save_message", { id });
}

/** Asks where to save the attachment. Resolves to `false` if the user cancels. */
export function saveAttachment(
  messageId: number,
  part: number,
): Promise<boolean> {
  return invoke("save_attachment", { messageId, part });
}

export function setRead(id: number, read: boolean): Promise<void> {
  return invoke("set_read", { id, read });
}

/** `null` marks every mailbox as read. */
export function markAllRead(mailboxId: number | null): Promise<void> {
  return invoke("mark_all_read", { mailboxId });
}

export function deleteMessage(id: number): Promise<void> {
  return invoke("delete_message", { id });
}

/** Asks the user first. Deletes the messages and keeps the mailbox. */
export function clearMailbox(id: number): Promise<void> {
  return invoke("clear_mailbox", { id });
}

/** Asks the user first. */
export function deleteMailbox(id: number): Promise<void> {
  return invoke("delete_mailbox", { id });
}

/** Mailboxes or messages were changed or removed. New mail has its own event. */
export function onMessagesChanged(handler: () => void): Promise<UnlistenFn> {
  return listen("messages-changed", handler);
}

export async function getRawSource(id: number): Promise<string> {
  const bytes = await invoke<ArrayBuffer>("get_raw_source", { id });
  return new TextDecoder().decode(bytes);
}

export function listMailboxes(): Promise<Mailbox[]> {
  return invoke<Mailbox[]>("list_mailboxes");
}

/** `null` lists every mailbox. */
/** `null` lists every mailbox. Blank `search` lists every message. */
export function listMessages(
  mailboxId: number | null,
  search: string,
): Promise<MessageSummary[]> {
  return invoke<MessageSummary[]>("list_messages", { mailboxId, search });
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
