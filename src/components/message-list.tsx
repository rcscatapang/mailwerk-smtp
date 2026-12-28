import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type WheelEvent,
} from "react";
import { Mail, MailOpen, Trash2 } from "lucide-react";
import { ProjectMark } from "@/components/project-mark";
import { useMouseDrag } from "@/hooks/use-mouse-drag";
import { formatShortTime, subjectText } from "@/lib/format";
import {
  deleteMessage,
  setRead,
  type MessageSummary,
  type RunAction,
} from "@/lib/tauri";
import { cn } from "@/lib/utils";

/** Relative to the root font size, like the text in the row. */
const ROW_HEIGHT_REM = 3.375;
/** The space between two rows, in pixels. It is part of the row height. */
const ROW_GAP = 2;
/** Extra rows drawn above and below, so fast scrolling shows no gaps. */
const OVERSCAN = 6;

export const MESSAGE_LIST_ID = "message-list";

interface MessageListProps {
  messages: MessageSummary[];
  selectedId: number | null;
  onSelect: (id: number) => void;
  onShowMenu: (message: MessageSummary) => void;
  run: RunAction;
  /** Rows name the mailbox and recipients in All mail, or else the sender. */
  showMailbox: boolean;
  /** In pixels. */
  rootFontSize: number;
}

/** Draws only the rows in view. Remount it, with `key`, to start at the top. */
export function MessageList({
  messages,
  selectedId,
  onSelect,
  onShowMenu,
  run,
  showMailbox,
  rootFontSize,
}: MessageListProps) {
  const rowHeight = Math.round(ROW_HEIGHT_REM * rootFontSize);
  const scroller = useRef<HTMLDivElement>(null);
  const [view, setView] = useState({ top: 0, height: 0 });
  /** The row whose actions a swipe revealed. */
  const swiped = useRef<HTMLElement | null>(null);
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
      element.scrollTop += added * rowHeight;
    }
    previousFirstId.current = messages[0]?.id;
  }, [messages]);

  useEffect(() => {
    const element = scroller.current;
    const index = messages.findIndex((message) => message.id === selectedId);
    if (!element || index < 0) return;
    const top = index * rowHeight;
    const bottom = top + rowHeight;
    if (top < element.scrollTop) {
      element.scrollTop = top;
    } else if (bottom > element.scrollTop + element.clientHeight) {
      element.scrollTop = bottom - element.clientHeight;
    }
    // Only a new selection scrolls the list, not mail that arrives.
  }, [selectedId]);

  /** Hides the actions of every other row. `null` hides them all. */
  function onSwipe(row: HTMLElement | null) {
    if (swiped.current !== row) hideActions(swiped.current);
    swiped.current = row;
  }

  function select(id: number) {
    onSwipe(null);
    onSelect(id);
  }

  const first = Math.max(0, Math.floor(view.top / rowHeight) - OVERSCAN);
  const last = Math.ceil((view.top + view.height) / rowHeight) + OVERSCAN;

  return (
    <div
      ref={scroller}
      id={MESSAGE_LIST_ID}
      role="listbox"
      aria-label="Messages"
      aria-activedescendant={
        selectedId === null ? undefined : `message-${selectedId}`
      }
      tabIndex={0}
      className={cn(
        "group/list relative min-h-0 flex-1 overflow-y-auto outline-none",
        // A selected row shows the focus with a stronger color.
        selectedId === null &&
          "focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset",
      )}
    >
      <div style={{ height: messages.length * rowHeight }}>
        {messages.slice(first, last).map((message, offset) => (
          <MessageRow
            key={message.id}
            message={message}
            top={(first + offset) * rowHeight}
            height={rowHeight - ROW_GAP}
            selected={message.id === selectedId}
            position={first + offset + 1}
            total={messages.length}
            onSelect={select}
            onShowMenu={onShowMenu}
            run={run}
            onSwipe={onSwipe}
            showMailbox={showMailbox}
          />
        ))}
      </div>
    </div>
  );
}

function hideActions(row: HTMLElement | null) {
  if (row) row.scrollLeft = 0;
}

interface MessageRowProps {
  message: MessageSummary;
  top: number;
  height: number;
  selected: boolean;
  position: number;
  total: number;
  onSelect: (id: number) => void;
  onShowMenu: (message: MessageSummary) => void;
  run: RunAction;
  onSwipe: (row: HTMLElement | null) => void;
  showMailbox: boolean;
}

/** Scrolls sideways, so that a swipe or a mouse drag reveals its actions. */
function MessageRow({
  message,
  top,
  height,
  selected,
  position,
  total,
  onSelect,
  onShowMenu,
  run,
  onSwipe,
  showMailbox,
}: MessageRowProps) {
  const row = useRef<HTMLDivElement>(null);

  const drag = useMouseDrag(row, () => onSwipe(row.current));

  function onWheel(event: WheelEvent<HTMLElement>) {
    const isSwipe = Math.abs(event.deltaX) > Math.abs(event.deltaY);
    if (isSwipe) event.currentTarget.style.scrollSnapType = "";
    onSwipe(isSwipe ? event.currentTarget : null);
  }

  function open() {
    if (drag.wasDragged()) return;
    if (row.current?.scrollLeft) hideActions(row.current);
    else onSelect(message.id);
  }

  function toggleRead() {
    hideActions(row.current);
    run(() => setRead(message.id, !message.isRead));
  }

  return (
    <div
      ref={row}
      id={`message-${message.id}`}
      role="option"
      aria-selected={selected}
      aria-posinset={position}
      aria-setsize={total}
      onContextMenu={(event) => {
        event.preventDefault();
        onShowMenu(message);
      }}
      onWheel={onWheel}
      style={{ top, height }}
      className={cn(
        "absolute inset-x-2 flex cursor-default snap-x snap-mandatory overflow-x-auto overflow-y-hidden overscroll-x-contain scroll-smooth rounded-lg text-xs text-muted-foreground motion-reduce:scroll-auto [&::-webkit-scrollbar]:hidden",
        selected
          ? "bg-primary/10 group-focus-visible/list:bg-primary/18 dark:bg-primary/15 dark:group-focus-visible/list:bg-primary/25"
          : "hover:bg-accent/60",
      )}
    >
      <div
        {...drag.handlers}
        onClick={open}
        className="flex w-full shrink-0 snap-start flex-col justify-center gap-0.5 pr-3 pl-5"
      >
        <div className="relative flex items-baseline justify-between gap-2">
          {!message.isRead && (
            <span className="absolute inset-y-0 -left-3.5 my-auto size-1.5 rounded-full bg-primary">
              <span className="sr-only">Unread</span>
            </span>
          )}
          <span
            dir="auto"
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
        <div className="flex justify-between gap-2">
          <span dir="auto" className="truncate">
            {showMailbox
              ? `To ${message.recipients.join(", ")}`
              : message.sender || "(no sender)"}
          </span>
          {showMailbox && (
            <span className="flex max-w-[45%] shrink-0 items-center gap-1.5">
              <ProjectMark
                mailboxId={message.mailboxId}
                name={message.mailbox}
              />
              <span dir="auto" className="truncate" title={message.mailbox}>
                {message.mailbox}
              </span>
            </span>
          )}
        </div>
      </div>
      {/* The right-click menu does the same without a trackpad. */}
      <div
        aria-hidden
        className="flex shrink-0 snap-end font-medium *:flex *:w-18 *:flex-col *:items-center *:justify-center *:gap-1 [&_svg]:size-4"
      >
        <button
          type="button"
          tabIndex={-1}
          className="bg-foreground/5 text-foreground hover:bg-foreground/10"
          onClick={toggleRead}
        >
          {message.isRead ? <Mail /> : <MailOpen />}
          {message.isRead ? "Unread" : "Read"}
        </button>
        <button
          type="button"
          tabIndex={-1}
          className="bg-red-600/10 text-red-700 hover:bg-red-600/20 dark:bg-red-400/15 dark:text-red-400 dark:hover:bg-red-400/25"
          onClick={() => run(() => deleteMessage(message.id))}
        >
          <Trash2 />
          Delete
        </button>
      </div>
    </div>
  );
}
