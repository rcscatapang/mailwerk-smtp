import { useQuery } from "@tanstack/react-query";
import { formatFullTime, subjectText } from "@/lib/format";
import { openMessage, type Message } from "@/lib/tauri";

export function MessagePane({ id }: { id: number | null }) {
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
        {id === null ? "Select a message to read it." : ""}
      </p>
    );
  }
  return (
    <>
      <MessageHeader message={message.data} />
      <pre className="min-h-0 flex-1 overflow-auto p-4 font-mono text-xs whitespace-pre-wrap select-text">
        {message.data.text ?? "This message has no text."}
      </pre>
    </>
  );
}

function MessageHeader({ message }: { message: Message }) {
  return (
    <header className="space-y-0.5 border-b px-4 py-2.5">
      <h1
        className="truncate text-base font-semibold select-text"
        title={subjectText(message.subject)}
      >
        {subjectText(message.subject)}
      </h1>
      <div className="flex flex-wrap justify-between gap-x-4 text-xs text-muted-foreground">
        <p className="min-w-0 grow basis-48 truncate select-text">
          {message.sender || "(no sender)"} to {message.recipients.join(", ")}
        </p>
        <time dateTime={message.receivedAt} className="shrink-0">
          {formatFullTime(message.receivedAt)}
        </time>
      </div>
    </header>
  );
}
