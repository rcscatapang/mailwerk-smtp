import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CheckCheck, Ellipsis, Settings } from "lucide-react";
import { ConnectProject } from "@/components/connect-project";
import { MailboxList } from "@/components/mailbox-list";
import { MessageList } from "@/components/message-list";
import { MessagePane } from "@/components/message-pane";
import { PaneDivider } from "@/components/pane-divider";
import { SearchField } from "@/components/search-field";
import { ServerProblem, ServerStatus } from "@/components/server-status";
import { SettingsPage } from "@/components/settings-page";
import { Button } from "@/components/ui/button";
import { useMenuCommands } from "@/hooks/use-menu-commands";
import { useStoredState } from "@/hooks/use-stored-state";
import { useTauriEvent } from "@/hooks/use-tauri-event";
import { showMailboxMenu } from "@/lib/mailbox-menu";
import { showMessageMenu } from "@/lib/message-menu";
import {
  isTextSize,
  ROOT_FONT_SIZES,
  stepTextSize,
  type TextSize,
} from "@/lib/text-size";
import {
  deleteMessage,
  listMailboxes,
  listMessages,
  markAllRead,
  NO_PROJECT,
  onMessagesChanged,
  onMessageStored,
  onShowMail,
  onShowSettings,
  saveMessage,
  setRead,
} from "@/lib/tauri";

const MAILBOXES = { min: 140, max: 320 };
/** Messages passed while an arrow key is held down stay unread. */
const READ_AFTER_MS = 200;
const MESSAGES = { min: 220, max: 520 };

const isNumber = (value: unknown) => typeof value === "number";
const isMailboxId = (value: unknown) => value === null || isNumber(value);

/** True where arrow and Delete keys already have a job, such as a text field. */
function handlesKeys(target: EventTarget | null) {
  return (
    target instanceof HTMLElement &&
    target.closest("input, textarea, select, [role=separator]") !== null
  );
}

export function MailWindow() {
  const queryClient = useQueryClient();
  const [mailboxesWidth, setMailboxesWidth] = useStoredState(
    "mailboxes-width",
    200,
    isNumber,
  );
  const [messagesWidth, setMessagesWidth] = useStoredState(
    "messages-width",
    320,
    isNumber,
  );
  const [storedMailboxId, setMailboxId] = useStoredState<number | null>(
    "mailbox",
    null,
    isMailboxId,
  );
  const [textSize, setTextSize] = useStoredState<TextSize>(
    "text-size",
    "normal",
    isTextSize,
  );
  const rootFontSize = ROOT_FONT_SIZES[textSize];
  const [search, setSearch] = useState("");
  /** A new key empties the search field. */
  const [searchKey, setSearchKey] = useState(0);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [showSettings, setShowSettings] = useState(false);

  // The email preview is a separate document, so it keeps its own size.
  useLayoutEffect(() => {
    document.documentElement.style.fontSize = `${rootFontSize}px`;
  }, [rootFontSize]);

  const mailboxes = useQuery({
    queryKey: ["mailboxes"],
    queryFn: listMailboxes,
  });
  // The stored mailbox may be gone, so fall back to All mail.
  const mailboxId =
    mailboxes.data?.find((mailbox) => mailbox.id === storedMailboxId)?.id ??
    null;
  const messages = useQuery({
    queryKey: ["messages", mailboxId, search],
    queryFn: () => listMessages(mailboxId, search),
    enabled: mailboxes.isSuccess,
  });

  const saveFromMenu = useMutation({ mutationFn: saveMessage });

  const refresh = useCallback(() => {
    void queryClient.invalidateQueries({ queryKey: ["mailboxes"] });
    void queryClient.invalidateQueries({ queryKey: ["messages"] });
  }, [queryClient]);
  useTauriEvent(useCallback(() => onMessageStored(refresh), [refresh]));
  useTauriEvent(useCallback(() => onMessagesChanged(refresh), [refresh]));

  useTauriEvent(
    useCallback(
      () =>
        onShowMail(({ mailboxId, messageId }) => {
          setMailboxId(mailboxId);
          setSelectedId(messageId);
          setSearch("");
          setSearchKey((key) => key + 1);
          setShowSettings(false);
        }),
      [setMailboxId],
    ),
  );
  useTauriEvent(
    useCallback(() => onShowSettings(() => setShowSettings(true)), []),
  );

  useEffect(() => {
    if (selectedId === null) return;
    const timer = setTimeout(
      () => void setRead(selectedId, true),
      READ_AFTER_MS,
    );
    return () => clearTimeout(timer);
  }, [selectedId]);

  useEffect(() => {
    // The list is not on screen, so its keys must not delete or open mail.
    if (showSettings) return;
    function onKeyDown(event: KeyboardEvent) {
      if (handlesKeys(event.target)) return;
      // Holding the key down must not empty the mailbox.
      if (event.key === "Backspace" && selectedId !== null && !event.repeat) {
        event.preventDefault();
        void deleteMessage(selectedId);
        return;
      }
      // The menu bar uses the arrow keys with modifiers.
      if (event.metaKey || event.altKey || event.ctrlKey) return;
      if (!messages.data?.length) return;
      const current = messages.data.findIndex(
        (message) => message.id === selectedId,
      );
      const next = {
        ArrowDown: current + 1,
        ArrowUp: Math.max(0, current - 1),
        Home: 0,
        End: messages.data.length - 1,
      }[event.key];
      if (next === undefined) return;
      event.preventDefault();
      const message = messages.data[next];
      if (message) setSelectedId(message.id);
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [messages.data, selectedId, showSettings]);

  function toggleRead() {
    const message = messages.data?.find(({ id }) => id === selectedId);
    if (message) void setRead(message.id, !message.isRead);
  }

  useMenuCommands({
    "larger-text": () => setTextSize(stepTextSize(textSize, 1)),
    "smaller-text": () => setTextSize(stepTextSize(textSize, -1)),
    "normal-text": () => setTextSize("normal"),
    // The mail is not on screen while Settings is open.
    ...(!showSettings && {
      "toggle-read": toggleRead,
      "mark-all-read": () => void markAllRead(mailboxId),
    }),
  });

  // When the open message is removed, open the one below it, or the one above
  // if it was the last.
  const listKey = `${mailboxId} ${search}`;
  const listed = useRef({ key: listKey, ids: [] as number[] });
  useEffect(() => {
    if (!messages.data) return;
    const before = listed.current;
    const ids = messages.data.map((message) => message.id);
    listed.current = { key: listKey, ids };
    const remaining = new Set(ids);
    if (selectedId === null || remaining.has(selectedId)) return;
    const index = before.key === listKey ? before.ids.indexOf(selectedId) : -1;
    if (index < 0) {
      // Outside the search results, or deleted with its mailbox.
      void queryClient.invalidateQueries({ queryKey: ["message", selectedId] });
      return;
    }
    const nearest = [
      ...before.ids.slice(index + 1),
      ...before.ids.slice(0, index).reverse(),
    ];
    setSelectedId(nearest.find((id) => remaining.has(id)) ?? null);
  }, [messages.data, listKey, selectedId, queryClient]);

  function selectMailbox(id: number | null) {
    setMailboxId(id);
    setSelectedId(null);
  }

  if (showSettings) {
    return (
      <SettingsPage
        sidebarWidth={mailboxesWidth}
        textSize={textSize}
        onTextSizeChange={setTextSize}
        onClose={() => setShowSettings(false)}
      />
    );
  }

  const error = mailboxes.error ?? messages.error ?? saveFromMenu.error;
  const mailbox = mailboxes.data?.find(({ id }) => id === mailboxId);
  const mailboxName = mailbox?.name ?? "All mail";
  const hasUnread = (mailbox ? [mailbox] : mailboxes.data)?.some(
    ({ unread }) => unread > 0,
  );

  return (
    <div className="flex h-screen flex-col overflow-hidden select-none">
      <ServerProblem />
      <div className="flex min-h-0 flex-1">
        <aside
          style={{ width: mailboxesWidth }}
          className="flex max-w-[25%] shrink-0 flex-col bg-muted/40"
        >
          <MailboxList
            mailboxes={mailboxes.data ?? []}
            selectedId={mailboxId}
            onSelect={selectMailbox}
            onShowMenu={(mailbox) => void showMailboxMenu(mailbox)}
          />
          <footer className="flex h-10 shrink-0 items-center justify-between gap-2 border-t pr-2.5 pl-4 text-xs text-muted-foreground">
            <ServerStatus />
            <Button
              variant="ghost"
              size="icon"
              className="ml-auto"
              aria-label="Settings"
              title="Settings (⌘,)"
              onClick={() => setShowSettings(true)}
            >
              <Settings aria-hidden />
            </Button>
          </footer>
        </aside>
        <PaneDivider
          label="Resize mailboxes"
          width={mailboxesWidth}
          onResize={setMailboxesWidth}
          {...MAILBOXES}
        />
        {mailboxes.data?.length === 0 ? (
          <FirstRun />
        ) : (
          <>
            <section
              style={{ width: messagesWidth }}
              className="flex max-w-[40%] shrink-0 flex-col"
            >
              <header>
                <div className="flex h-13 items-center gap-1 pr-2.5 pl-4">
                  <h2 className="mr-auto truncate text-base font-semibold">
                    {mailboxName}
                  </h2>
                  <Button
                    variant="ghost"
                    size="icon"
                    aria-label="Mark all as read"
                    title="Mark all as read (⌥⌘U)"
                    disabled={!hasUnread}
                    onClick={() => void markAllRead(mailboxId)}
                  >
                    <CheckCheck aria-hidden />
                  </Button>
                  {mailbox && (
                    <Button
                      variant="ghost"
                      size="icon"
                      aria-label="Mailbox actions"
                      title="Mailbox actions"
                      onClick={() => void showMailboxMenu(mailbox)}
                    >
                      <Ellipsis aria-hidden />
                    </Button>
                  )}
                </div>
                <div className="flex h-10 flex-col justify-center border-b px-4">
                  <SearchField
                    key={searchKey}
                    initial={search}
                    onSearch={setSearch}
                  />
                </div>
              </header>
              {mailbox?.name === NO_PROJECT && (
                <p className="border-b px-4 py-2 text-xs text-muted-foreground">
                  Sent without a username. Set MAIL_USERNAME in a project to
                  give it its own mailbox.
                </p>
              )}
              {error && (
                <p role="alert" className="p-4 text-sm text-destructive">
                  {String(error)}
                </p>
              )}
              {messages.data?.length === 0 && (
                <p className="m-auto max-w-full p-4 text-center text-sm break-words text-muted-foreground">
                  {search
                    ? `No messages in ${mailboxName} match "${search}".`
                    : "No messages yet."}
                </p>
              )}
              {!!messages.data?.length && (
                <MessageList
                  key={listKey}
                  messages={messages.data}
                  selectedId={selectedId}
                  onSelect={setSelectedId}
                  onShowMenu={(message) =>
                    void showMessageMenu(message, saveFromMenu.mutate)
                  }
                  showMailbox={mailboxId === null}
                  rootFontSize={rootFontSize}
                />
              )}
            </section>
            <PaneDivider
              label="Resize messages"
              width={messagesWidth}
              onResize={setMessagesWidth}
              {...MESSAGES}
            />
            <main className="flex min-w-0 flex-1 flex-col">
              <MessagePane
                id={selectedId}
                onDelete={(id) => void deleteMessage(id)}
              />
            </main>
          </>
        )}
      </div>
    </div>
  );
}

function FirstRun() {
  return (
    <main className="min-w-0 flex-1 overflow-y-auto">
      <div className="mx-auto max-w-lg space-y-6 px-6 py-12">
        <div className="space-y-1">
          <h1 className="text-lg font-semibold">Connect your first project</h1>
          <p className="text-sm text-muted-foreground">
            Mail that your project sends to Mailwerk appears here. It is never
            delivered to anyone.
          </p>
        </div>
        <ConnectProject />
      </div>
    </main>
  );
}
