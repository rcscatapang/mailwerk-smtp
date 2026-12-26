import { BellOff, Inbox, Mails, type LucideIcon } from "lucide-react";
import { SidebarButton } from "@/components/sidebar-button";
import { NO_PROJECT, type Mailbox } from "@/lib/tauri";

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
  const noProject = mailboxes.find(({ name }) => name === NO_PROJECT);
  const projects = mailboxes.filter((mailbox) => mailbox !== noProject);

  const mailboxRow = (mailbox: Mailbox) => (
    <MailboxRow
      key={mailbox.id}
      icon={Inbox}
      name={mailbox.name}
      unread={mailbox.unread}
      muted={mailbox.muted}
      selected={mailbox.id === selectedId}
      onSelect={() => onSelect(mailbox.id)}
      onShowMenu={() => onShowMenu(mailbox)}
    />
  );

  return (
    <nav
      aria-label="Mailboxes"
      className="min-h-0 flex-1 overflow-y-auto px-2 py-2.5"
    >
      <ul className="space-y-0.5">
        <MailboxRow
          icon={Mails}
          name="All mail"
          unread={allUnread}
          selected={selectedId === null}
          onSelect={() => onSelect(null)}
        />
        {noProject && mailboxRow(noProject)}
      </ul>
      {projects.length > 0 && (
        <>
          <h2
            id="projects-heading"
            className="px-2 pt-4 pb-1 text-xs font-medium text-muted-foreground"
          >
            Projects
          </h2>
          <ul aria-labelledby="projects-heading" className="space-y-0.5">
            {projects.map(mailboxRow)}
          </ul>
        </>
      )}
    </nav>
  );
}

interface MailboxRowProps {
  icon: LucideIcon;
  name: string;
  unread: number;
  muted?: boolean;
  selected: boolean;
  onSelect: () => void;
  onShowMenu?: () => void;
}

function MailboxRow({
  icon,
  name,
  unread,
  muted = false,
  selected,
  onSelect,
  onShowMenu,
}: MailboxRowProps) {
  return (
    <li>
      <SidebarButton
        icon={icon}
        selected={selected}
        onClick={onSelect}
        onContextMenu={(event) => {
          event.preventDefault();
          onShowMenu?.();
        }}
      >
        <span className="truncate" title={name}>
          {name}
        </span>
        {muted && (
          <>
            <BellOff
              aria-hidden
              className="size-3 shrink-0 text-muted-foreground"
            />
            <span className="sr-only">Muted</span>
          </>
        )}
        {unread > 0 && (
          <span className="ml-auto text-xs text-muted-foreground tabular-nums">
            {unread.toLocaleString()}
            <span className="sr-only"> unread</span>
          </span>
        )}
      </SidebarButton>
    </li>
  );
}
