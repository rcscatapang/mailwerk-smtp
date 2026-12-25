import { useEffect } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { listMessages, onMessageStored } from "@/lib/tauri";

const timeFormat = new Intl.DateTimeFormat(undefined, {
  dateStyle: "medium",
  timeStyle: "short",
});

export function MessageList() {
  const queryClient = useQueryClient();
  const messages = useQuery({ queryKey: ["messages"], queryFn: listMessages });

  useEffect(() => {
    const unlisten = onMessageStored(() => {
      void queryClient.invalidateQueries({ queryKey: ["messages"] });
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [queryClient]);

  if (messages.isPending) {
    return <p className="text-sm text-muted-foreground">Loading…</p>;
  }
  if (messages.isError) {
    return (
      <p role="alert" className="text-sm text-destructive">
        {String(messages.error)}
      </p>
    );
  }
  if (messages.data.length === 0) {
    return <p className="text-sm text-muted-foreground">No messages yet.</p>;
  }

  return (
    <ul className="divide-y rounded-md border">
      {messages.data.map((message) => (
        <li key={message.id} className="space-y-1 px-4 py-3 text-sm">
          <div className="flex justify-between gap-4">
            <span className="truncate font-medium">
              {message.subject || "(no subject)"}
            </span>
            <time
              dateTime={message.receivedAt}
              className="shrink-0 text-muted-foreground"
            >
              {timeFormat.format(new Date(message.receivedAt))}
            </time>
          </div>
          <div className="flex justify-between gap-4 text-muted-foreground">
            <span className="truncate">{message.sender}</span>
            <span className="max-w-48 shrink-0 truncate">
              {message.mailbox}
            </span>
          </div>
        </li>
      ))}
    </ul>
  );
}
