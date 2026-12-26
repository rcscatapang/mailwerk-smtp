import { useEffect, useRef, type ReactNode } from "react";
import { BellOff, Mails } from "lucide-react";
import { ProjectMark } from "@/components/project-mark";
import { SidebarButton } from "@/components/sidebar-button";
import { useMenuCommands } from "@/hooks/use-menu-commands";
import { formatCount } from "@/lib/format";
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

  /** Selects the mailbox `step` rows below, or above when negative. */
  function selectNearby(step: number) {
    const ids = [null, ...projects.map(({ id }) => id)];
    if (noProject) ids.splice(1, 0, noProject.id);
    const next = ids[ids.indexOf(selectedId) + step];
    if (next !== undefined) onSelect(next);
  }

  useMenuCommands({
    "previous-mailbox": () => selectNearby(-1),
    "next-mailbox": () => selectNearby(1),
  });

  const mailboxRow = (mailbox: Mailbox) => (
    <MailboxRow
      key={mailbox.id}
      icon={<ProjectMark mailboxId={mailbox.id} name={mailbox.name} />}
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
      className="min-h-0 flex-1 overflow-y-auto px-2 pb-2.5"
    >
      <ul className="space-y-0.5">
        <MailboxRow
          icon={<Mails />}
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
  icon: ReactNode;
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
  const row = useRef<HTMLLIElement>(null);

  // A shortcut can select a mailbox that is out of view.
  useEffect(() => {
    if (selected) row.current?.scrollIntoView({ block: "nearest" });
  }, [selected]);

  return (
    <li ref={row}>
      <SidebarButton
        icon={icon}
        selected={selected}
        onClick={onSelect}
        onContextMenu={(event) => {
          event.preventDefault();
          onShowMenu?.();
        }}
      >
        <span dir="auto" className="truncate" title={name}>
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
            {formatCount(unread)}
            <span className="sr-only"> unread</span>
          </span>
        )}
      </SidebarButton>
    </li>
  );
}
