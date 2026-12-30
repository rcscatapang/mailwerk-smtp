import { useState } from "react";
import { CheckCheck, Ellipsis, Search } from "lucide-react";
import { SearchField } from "@/components/search-field";
import { Button } from "@/components/ui/button";
import { useMenuCommands } from "@/hooks/use-menu-commands";
import { showMailboxMenu } from "@/lib/mailbox-menu";
import { KEYS } from "@/lib/shortcuts";
import { markAllRead, type Mailbox, type RunAction } from "@/lib/tauri";

interface ListHeaderProps {
  /** `undefined` is All mail. */
  mailbox: Mailbox | undefined;
  mailboxName: string;
  hasUnread: boolean;
  search: string;
  onSearch: (text: string) => void;
  run: RunAction;
}

/** Names the open mailbox. Cmd+F puts a search field in place of the name. */
export function ListHeader({
  mailbox,
  mailboxName,
  hasUnread,
  search,
  onSearch,
  run,
}: ListHeaderProps) {
  const [isSearching, setIsSearching] = useState(search !== "");
  /** The field had the focus when it closed, so its button takes it. */
  const [returnsFocus, setReturnsFocus] = useState(false);

  useMenuCommands({ search: () => setIsSearching(true) });

  function close(returnFocus: boolean) {
    setReturnsFocus(returnFocus);
    setIsSearching(false);
  }

  if (isSearching) {
    return (
      <header
        data-tauri-drag-region="deep"
        className="flex h-13 shrink-0 items-center px-2"
      >
        <SearchField initial={search} onSearch={onSearch} onClose={close} />
      </header>
    );
  }
  return (
    <header
      data-tauri-drag-region="deep"
      className="flex h-13 shrink-0 items-center gap-1 pr-3.5 pl-7"
    >
      <h2
        dir="auto"
        className="mr-auto truncate text-base font-semibold"
        title={mailboxName}
      >
        {mailboxName}
      </h2>
      <Button
        variant="ghost"
        size="icon"
        aria-label="Search messages"
        title={`Search messages (${KEYS.search})`}
        autoFocus={returnsFocus}
        onClick={() => setIsSearching(true)}
      >
        <Search aria-hidden />
      </Button>
      <Button
        variant="ghost"
        size="icon"
        aria-label="Mark all as read"
        title={`Mark all as read (${KEYS.markAllRead})`}
        disabled={!hasUnread}
        onClick={() => run(() => markAllRead(mailbox?.id ?? null))}
      >
        <CheckCheck aria-hidden />
      </Button>
      {mailbox && (
        <Button
          variant="ghost"
          size="icon"
          aria-label="Mailbox actions"
          title="Mailbox actions"
          onClick={() => void showMailboxMenu(mailbox, run)}
        >
          <Ellipsis aria-hidden />
        </Button>
      )}
    </header>
  );
}
