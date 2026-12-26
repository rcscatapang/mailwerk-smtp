import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { formatShortTime, subjectText } from "@/lib/format";
import type { MessageSummary } from "@/lib/tauri";
import { cn } from "@/lib/utils";

const ROW_HEIGHT = 72;
/** Extra rows drawn above and below, so fast scrolling shows no gaps. */
const OVERSCAN = 6;

interface MessageListProps {
  messages: MessageSummary[];
  selectedId: number | null;
  onSelect: (id: number) => void;
  showMailbox: boolean;
}

/** Draws only the rows in view. Remount it, with `key`, to start at the top. */
export function MessageList({
  messages,
  selectedId,
  onSelect,
  showMailbox,
}: MessageListProps) {
  const scroller = useRef<HTMLDivElement>(null);
  const [view, setView] = useState({ top: 0, height: 0 });
  const previousFirstId = useRef<number | undefined>(undefined);

  useLayoutEffect(() => {
    const element = scroller.current;
    if (!element) return;
    const measure = () =>
      setView({ top: element.scrollTop, height: element.clientHeight });
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    element.addEventListener("scroll", measure, { passive: true });
    return () => {
      observer.disconnect();
      element.removeEventListener("scroll", measure);
    };
  }, []);

  // New mail is added at the top. Unless the list is at the top already, keep
  // the rows in view where they are.
  useLayoutEffect(() => {
    const element = scroller.current;
    const added = messages.findIndex(
      (message) => message.id === previousFirstId.current,
    );
    if (element && added > 0 && element.scrollTop > 0) {
      element.scrollTop += added * ROW_HEIGHT;
    }
    previousFirstId.current = messages[0]?.id;
  }, [messages]);

  useEffect(() => {
    const element = scroller.current;
    const index = messages.findIndex((message) => message.id === selectedId);
    if (!element || index < 0) return;
    const top = index * ROW_HEIGHT;
    const bottom = top + ROW_HEIGHT;
    if (top < element.scrollTop) {
      element.scrollTop = top;
    } else if (bottom > element.scrollTop + element.clientHeight) {
      element.scrollTop = bottom - element.clientHeight;
    }
    // Only a new selection scrolls the list, not mail that arrives.
  }, [selectedId]);

  const first = Math.max(0, Math.floor(view.top / ROW_HEIGHT) - OVERSCAN);
  const last = Math.ceil((view.top + view.height) / ROW_HEIGHT) + OVERSCAN;

  return (
    <div
      ref={scroller}
      role="listbox"
      aria-label="Messages"
      aria-activedescendant={
        selectedId === null ? undefined : `message-${selectedId}`
      }
      tabIndex={0}
      className="relative min-h-0 flex-1 overflow-y-auto outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset"
    >
      <div style={{ height: messages.length * ROW_HEIGHT }}>
        {messages.slice(first, last).map((message, offset) => (
          <MessageRow
            key={message.id}
            message={message}
            top={(first + offset) * ROW_HEIGHT}
            selected={message.id === selectedId}
            position={first + offset + 1}
            total={messages.length}
            onSelect={onSelect}
            showMailbox={showMailbox}
          />
        ))}
      </div>
    </div>
  );
}

interface MessageRowProps {
  message: MessageSummary;
  top: number;
  selected: boolean;
  position: number;
  total: number;
  onSelect: (id: number) => void;
  showMailbox: boolean;
}

function MessageRow({
  message,
  top,
  selected,
  position,
  total,
  onSelect,
  showMailbox,
}: MessageRowProps) {
  return (
    <div
      id={`message-${message.id}`}
      role="option"
      aria-selected={selected}
      aria-posinset={position}
      aria-setsize={total}
      onClick={() => onSelect(message.id)}
      style={{ top, height: ROW_HEIGHT }}
      className={cn(
        "absolute inset-x-0 flex cursor-default flex-col justify-center gap-0.5 border-b px-4 text-xs text-muted-foreground",
        selected ? "bg-accent" : "hover:bg-accent/50",
      )}
    >
      <div className="flex items-baseline justify-between gap-2">
        {!message.isRead && (
          <span className="size-2 shrink-0 self-center rounded-full bg-blue-500">
            <span className="sr-only">Unread</span>
          </span>
        )}
        <span
          className={cn(
            "mr-auto truncate text-sm text-foreground",
            !message.isRead && "font-semibold",
          )}
        >
          {subjectText(message.subject)}
        </span>
        <time dateTime={message.receivedAt} className="shrink-0">
          {formatShortTime(message.receivedAt)}
        </time>
      </div>
      <span className="truncate">{message.sender || "(no sender)"}</span>
      <div className="flex justify-between gap-2">
        <span className="truncate">To {message.recipients.join(", ")}</span>
        {showMailbox && (
          <span className="max-w-[45%] shrink-0 truncate">
            {message.mailbox}
          </span>
        )}
      </div>
    </div>
  );
}
