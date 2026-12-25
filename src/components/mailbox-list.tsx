import { BellOff, Inbox, Mails } from "lucide-react";
import type { Mailbox } from "@/lib/tauri";
import { cn } from "@/lib/utils";

interface MailboxListProps {
  mailboxes: Mailbox[];
  /** `null` is All mail. */
  selectedId: number | null;
  onSelect: (id: number | null) => void;
  onShowMenu: (mailbox: Mailbox) => void;
}

export function MailboxList({
  mailboxes,
  selectedId,
  onSelect,
  onShowMenu,
}: MailboxListProps) {
  const allUnread = mailboxes.reduce((sum, { unread }) => sum + unread, 0);
  const rows = [
    { id: null, name: "All mail", unread: allUnread, muted: false },
    ...mailboxes,
  ];

  return (
    <nav aria-label="Mailboxes" className="min-h-0 flex-1 overflow-y-auto p-2">
      <ul className="space-y-0.5">
        {rows.map((row) => {
          const Icon = row.id === null ? Mails : Inbox;
          const selected = row.id === selectedId;
          return (
            <li key={row.id}>
              <button
                type="button"
                aria-current={selected || undefined}
                onClick={() => onSelect(row.id)}
                onContextMenu={(event) => {
                  event.preventDefault();
                  if (row.id !== null) onShowMenu(row);
                }}
                className={cn(
                  "flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring",
                  selected && "bg-accent font-medium",
                )}
              >
                <Icon
                  aria-hidden
                  className="size-4 shrink-0 text-muted-foreground"
                />
                <span className="truncate" title={row.name}>
                  {row.name}
                </span>
                {row.muted && (
                  <>
                    <BellOff
                      aria-hidden
                      className="size-3 shrink-0 text-muted-foreground"
                    />
                    <span className="sr-only">Muted</span>
                  </>
                )}
                {row.unread > 0 && (
                  <span className="ml-auto text-xs text-muted-foreground tabular-nums">
                    {row.unread.toLocaleString()}
                    <span className="sr-only"> unread</span>
                  </span>
                )}
              </button>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}
