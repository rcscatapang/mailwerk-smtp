import { useState } from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { Download, Info, Trash2 } from "lucide-react";
import { AttachmentRow } from "@/components/attachment-row";
import { CheckSwap } from "@/components/check-swap";
import { MessageViews } from "@/components/message-views";
import { Button } from "@/components/ui/button";
import { useJustDone } from "@/hooks/use-just-done";
import { useMenuCommands } from "@/hooks/use-menu-commands";
import { formatFullTime, formatSize, subjectText } from "@/lib/format";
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
      <p role="alert" className="p-6 text-sm text-destructive">
        {String(message.error)}
      </p>
    );
  }
  if (!message.data) {
    return (
      <p className="m-auto text-sm text-muted-foreground">
        {id === null && "Select a message to read it."}
        {message.isSuccess && id !== null && "This message was deleted."}
      </p>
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
      <div className="flex h-13 items-center gap-1 pr-2.5 pl-4">
        <div className="min-w-0 flex-1 pr-3">
          <h1
            className="truncate text-base font-semibold select-text"
            title={subjectText(message.subject)}
          >
            {subjectText(message.subject)}
          </h1>
          <p className="truncate text-xs text-muted-foreground select-text">
            <span className="text-foreground">
              {message.sender || "(no sender)"}
            </span>{" "}
            to {message.recipients.join(", ")}
          </p>
        </div>
        <Button
          variant="ghost"
          size="icon"
          className="aria-expanded:bg-accent"
          aria-label="Details"
          title={showDetails ? "Hide details (⌘I)" : "Show details (⌘I)"}
          aria-expanded={showDetails}
          onClick={() => setShowDetails(!showDetails)}
        >
          <Info aria-hidden />
        </Button>
        <Button
          variant="ghost"
          size="icon"
          aria-label="Save message"
          title="Save as .eml (⌘S)"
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
          title="Delete message (⌫)"
          onClick={() => onDelete(message.id)}
        >
          <Trash2 aria-hidden />
        </Button>
      </div>
      {save.isError && save.variables === message.id && (
        <p role="alert" className="px-4 pb-2 text-xs text-destructive">
          {String(save.error)}
        </p>
      )}
      {showDetails && <Details message={message} />}
    </header>
  );
}

function Details({ message }: { message: Message }) {
  return (
    <dl className="grid max-h-48 grid-cols-[max-content_1fr] gap-x-4 gap-y-1 overflow-y-auto px-4 pb-2 text-xs break-words select-text [&_dd]:min-w-0 [&_dt]:text-muted-foreground">
      <dt>Received</dt>
      <dd>
        <time dateTime={message.receivedAt}>
          {formatFullTime(message.receivedAt)}
        </time>
      </dd>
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
      <dt>Message-ID</dt>
      <dd>{message.messageId ?? "(none)"}</dd>
      <dt>Size</dt>
      <dd>{formatSize(message.size)}</dd>
      <dt>Mailbox</dt>
      <dd>{message.mailbox}</dd>
    </dl>
  );
}
