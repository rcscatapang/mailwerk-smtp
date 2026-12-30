import { useCallback } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { useTauriEvent } from "@/hooks/use-tauri-event";
import { formatFullTime, formatShortTime } from "@/lib/format";
import {
  clearFailedSends,
  listFailedSends,
  onFailedSendsChanged,
  type FailedSend,
} from "@/lib/tauri";

/** The messages that apps could not send, until the user dismisses them. */
export function FailedSends() {
  const queryClient = useQueryClient();
  const failed = useQuery({
    queryKey: ["failed-sends"],
    queryFn: listFailedSends,
  });
  const dismiss = useMutation({ mutationFn: clearFailedSends });

  useTauriEvent(
    useCallback(
      () =>
        onFailedSendsChanged(() => {
          void queryClient.invalidateQueries({ queryKey: ["failed-sends"] });
        }),
      [queryClient],
    ),
  );

  if (!failed.data?.length) return null;

  return (
    <section
      aria-label="Failed sends"
      className="flex max-h-[40%] shrink-0 flex-col bg-destructive/8"
    >
      <header
        data-tauri-drag-region="deep"
        className="flex items-center justify-between gap-4 px-4 pt-3"
      >
        <p role="status" className="text-sm font-semibold">
          {failed.data.length === 1
            ? "Mailwerk did not get a message that an app sent."
            : `Mailwerk did not get ${failed.data.length} messages that apps sent.`}
        </p>
        <Button
          variant="outline"
          disabled={dismiss.isPending}
          onClick={() => dismiss.mutate()}
        >
          Dismiss
        </Button>
      </header>
      <ul className="min-h-0 divide-y overflow-y-auto px-4 pb-1 text-sm select-text">
        {failed.data.map((send, index) => (
          <FailedSendItem key={`${send.failedAt}-${index}`} send={send} />
        ))}
      </ul>
    </section>
  );
}

function FailedSendItem({ send }: { send: FailedSend }) {
  return (
    <li className="space-y-1 py-2.5">
      <p className="wrap-anywhere">{send.reason}</p>
      <p className="text-xs wrap-anywhere text-muted-foreground">
        <time dateTime={send.failedAt} title={formatFullTime(send.failedAt)}>
          {formatShortTime(send.failedAt)}
        </time>
        , {send.username?.trim() || "sent without a username"}
      </p>
      <details className="text-xs">
        <summary className="w-fit text-muted-foreground hover:text-foreground">
          SMTP conversation
        </summary>
        <pre className="pt-1 font-mono wrap-anywhere whitespace-pre-wrap">
          {send.conversation}
        </pre>
      </details>
    </li>
  );
}
