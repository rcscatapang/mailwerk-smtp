import { useState } from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { Download, Info, Trash2 } from "lucide-react";
import { AttachmentRow } from "@/components/attachment-row";
import { DragStrip } from "@/components/drag-strip";
import { CheckSwap } from "@/components/check-swap";
import { MessageViews } from "@/components/message-views";
import { Button } from "@/components/ui/button";
import { useJustDone } from "@/hooks/use-just-done";
import { useMenuCommands } from "@/hooks/use-menu-commands";
import { formatFullTime, formatSize, subjectText } from "@/lib/format";
import { KEYS } from "@/lib/shortcuts";
import { openMessage, saveMessage, type Message } from "@/lib/tauri";

interface MessagePaneProps {
  id: number | null;
  onDelete: (id: number) => void;
}

export function MessagePane({ id, onDelete }: MessagePaneProps) {
  const message = useQuery({
    queryKey: ["message", id],
    queryFn: () => (id === null ? null : openMessage(id)),
    // Keeps the last message on screen while the next one loads.
    placeholderData: (previous) => (id === null ? null : previous),
  });

  if (message.isError) {
    return (
      <>
        <DragStrip />
        <p role="alert" className="px-4 text-sm wrap-anywhere text-destructive">
          {String(message.error)}
        </p>
      </>
    );
  }
  if (!message.data) {
    return (
      <>
        <DragStrip />
        <p className="m-auto text-sm text-muted-foreground">
          {id === null && "Select a message to read it."}
          {message.isSuccess &&
            !message.isPlaceholderData &&
            id !== null &&
            "This message was deleted."}
        </p>
      </>
    );
  }
  return (
    <>
      <MessageHeader message={message.data} onDelete={onDelete} />
      <AttachmentRow key={message.data.id} message={message.data} />
      <MessageViews message={message.data} />
    </>
  );
}

interface MessageHeaderProps {
  message: Message;
  onDelete: (id: number) => void;
}

function MessageHeader({ message, onDelete }: MessageHeaderProps) {
  const [showDetails, setShowDetails] = useState(false);
  const save = useMutation({ mutationFn: saveMessage });
  const justSaved = useJustDone(
    save.data === true && save.variables === message.id,
    save.submittedAt,
  );

  useMenuCommands({
    "save-message": () => {
      if (!save.isPending) save.mutate(message.id);
    },
    "toggle-details": () => setShowDetails(!showDetails),
  });

  return (
    <header>
      <div
        data-tauri-drag-region="deep"
        className="flex h-13 items-center gap-1 pr-2.5 pl-4"
      >
        <h1
          dir="auto"
          // Dragging selects the subject in place of moving the window.
          data-tauri-drag-region="false"
          className="mr-auto line-clamp-2 min-w-0 pr-3 text-base leading-tight font-semibold wrap-anywhere select-text"
          title={subjectText(message.subject)}
        >
          {subjectText(message.subject)}
        </h1>
        <Button
          variant="ghost"
          size="icon"
          className="aria-expanded:text-primary"
          aria-label="Details"
          title={`${showDetails ? "Hide" : "Show"} details (${KEYS.toggleDetails})`}
          aria-expanded={showDetails}
          onClick={() => setShowDetails(!showDetails)}
        >
          <Info aria-hidden />
        </Button>
        <Button
          variant="ghost"
          size="icon"
          aria-label="Save message"
          title={`Save as .eml (${KEYS.saveMessage})`}
          disabled={save.isPending}
          onClick={() => save.mutate(message.id)}
        >
          <CheckSwap done={justSaved}>
            <Download aria-hidden />
          </CheckSwap>
        </Button>
        <Button
          variant="ghost"
          size="icon"
          aria-label="Delete message"
          title={`Delete message (${KEYS.deleteMessage})`}
          onClick={() => onDelete(message.id)}
        >
          <Trash2 aria-hidden />
        </Button>
      </div>
      <div className="space-y-0.5 px-4 text-xs text-muted-foreground select-text">
        <div className="flex items-baseline justify-between gap-4">
          <p
            dir="auto"
            className="truncate text-sm text-foreground"
            title={message.sender}
          >
            {message.sender || "(no sender)"}
          </p>
          <time dateTime={message.receivedAt} className="shrink-0">
            {formatFullTime(message.receivedAt)}
          </time>
        </div>
        {message.sentAt && isFarFrom(message.sentAt, message.receivedAt) && (
          <p>Date header {formatFullTime(message.sentAt)}</p>
        )}
        <People label="To" people={message.to} />
        <People label="Cc" people={message.cc} />
        <People label="Bcc" people={message.hiddenRecipients} />
        <People label="Reply-To" people={message.replyTo} />
      </div>
      {save.isError && save.variables === message.id && (
        <p role="alert" className="px-4 pt-2 text-xs text-destructive">
          {String(save.error)}
        </p>
      )}
      {showDetails && <Details message={message} />}
    </header>
  );
}

/** Sending takes a moment, so a small difference is no mistake. */
function isFarFrom(sentAt: string, receivedAt: string): boolean {
  const difference = Date.parse(receivedAt) - Date.parse(sentAt);
  return Math.abs(difference) > 60_000;
}

function People({ label, people }: { label: string; people: string[] }) {
  if (people.length === 0) return null;
  const names = people.join(", ");
  return (
    <p className="truncate" title={names}>
      {label} <bdi>{names}</bdi>
    </p>
  );
}

function Details({ message }: { message: Message }) {
  return (
    <dl className="grid max-h-48 grid-cols-[max-content_1fr] gap-x-4 gap-y-1 overflow-y-auto px-4 pt-3 text-xs break-words select-text [&_dd]:min-w-0 [&_dt]:text-muted-foreground">
      <dt>Sent from</dt>
      <dd>{message.envelopeFrom || "(empty)"}</dd>
      <dt>Delivered to</dt>
      <dd>
        <ul>
          {message.recipients.map((recipient, index) => (
            <li key={index}>
              {recipient}
              {message.hiddenRecipients.includes(recipient) && (
                <span className="text-muted-foreground">
                  {" "}
                  (Bcc: not in the To or Cc header)
                </span>
              )}
            </li>
          ))}
        </ul>
      </dd>
      <dt>Date header</dt>
      <dd>{message.sentAt ? formatFullTime(message.sentAt) : "(none)"}</dd>
      <dt>Message-ID</dt>
      <dd>{message.messageId ?? "(none)"}</dd>
      <dt>Size</dt>
      <dd>{formatSize(message.size)}</dd>
      <dt>Mailbox</dt>
      <dd>{message.mailbox}</dd>
    </dl>
  );
}
