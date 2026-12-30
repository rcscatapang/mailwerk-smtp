import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useReducer,
  useRef,
  useState,
} from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Plug, Settings } from "lucide-react";
import { ConnectProject } from "@/components/connect-project";
import { FailedSends } from "@/components/failed-sends";
import { ListHeader } from "@/components/list-header";
import { MailboxList } from "@/components/mailbox-list";
import { MESSAGE_LIST_ID, MessageList } from "@/components/message-list";
import { MessagePane } from "@/components/message-pane";
import { PaneDivider } from "@/components/pane-divider";
import { ServerProblem, ServerStatus } from "@/components/server-status";
import { DragStrip } from "@/components/drag-strip";
import { SettingsPage, type SettingsSection } from "@/components/settings-page";
import { Button } from "@/components/ui/button";
import { useMenuCommands } from "@/hooks/use-menu-commands";
import { useStoredState } from "@/hooks/use-stored-state";
import { useTauriEvent } from "@/hooks/use-tauri-event";
import { FONT_FAMILIES, isFont, type Font } from "@/lib/font";
import { showMailboxMenu } from "@/lib/mailbox-menu";
import { showMessageMenu } from "@/lib/message-menu";
import { nearestMessage } from "@/lib/nearest-message";
import { IS_WINDOWS } from "@/lib/platform";
import { KEYS } from "@/lib/shortcuts";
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

const MAILBOXES = { min: 180, max: 320 };
/** Messages passed while an arrow key is held down stay unread. */
const READ_AFTER_MS = 200;
/** The delete key of a Mac reports "Backspace". */
const DELETE_KEY = IS_WINDOWS ? "Delete" : "Backspace";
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

export function MailWindow({ onShowAbout }: { onShowAbout: () => void }) {
  const queryClient = useQueryClient();
  const [storedWidth, setMailboxesWidth] = useStoredState(
    "mailboxes-width",
    200,
    isNumber,
  );
  const mailboxesWidth = Math.max(MAILBOXES.min, storedWidth);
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
  const [font, setFont] = useStoredState<Font>("font", "system", isFont);
  const [search, setSearch] = useState("");
  /** A new key empties and closes the search field. */
  const [searchKey, setSearchKey] = useState(0);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  /** The section that Settings opens with. `null` while it is closed. */
  const [settingsSection, setSettingsSection] =
    useState<SettingsSection | null>(null);
  const [, redraw] = useReducer((count: number) => count + 1, 0);

  // The day or the time zone may have changed since the times were drawn.
  useEffect(() => {
    window.addEventListener("focus", redraw);
    return () => window.removeEventListener("focus", redraw);
  }, []);

  // The email preview is a separate document, so it keeps its own size.
  useLayoutEffect(() => {
    document.documentElement.style.fontSize = `${rootFontSize}px`;
  }, [rootFontSize]);

  // Code keeps the mono font, and the email preview keeps its own fonts.
  useLayoutEffect(() => {
    document.documentElement.style.setProperty(
      "--font-sans",
      FONT_FAMILIES[font],
    );
  }, [font]);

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
  const action = useMutation({
    mutationFn: (change: () => Promise<void>) => change(),
  });
  const run = action.mutate;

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
          setSettingsSection(null);
        }),
      [setMailboxId],
    ),
  );
  useTauriEvent(
    useCallback(() => onShowSettings(() => setSettingsSection("general")), []),
  );

  useEffect(() => {
    if (selectedId === null) return;
    const timer = setTimeout(
      () => run(() => setRead(selectedId, true)),
      READ_AFTER_MS,
    );
    return () => clearTimeout(timer);
  }, [selectedId, run]);

  useEffect(() => {
    // The list is not on screen, so its keys must not delete or open mail.
    if (settingsSection) return;
    function onKeyDown(event: KeyboardEvent) {
      if (handlesKeys(event.target)) return;
      // Holding the key down must not empty the mailbox.
      if (event.key === DELETE_KEY && selectedId !== null && !event.repeat) {
        event.preventDefault();
        run(() => deleteMessage(selectedId));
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
  }, [messages.data, selectedId, settingsSection, run]);

  function toggleRead() {
    const message = messages.data?.find(({ id }) => id === selectedId);
    if (message) run(() => setRead(message.id, !message.isRead));
  }

  /** `onKeyDown` handles the key while the email does not have the focus. */
  function deleteFromEmail() {
    if (!(document.activeElement instanceof HTMLIFrameElement)) return;
    if (selectedId !== null) run(() => deleteMessage(selectedId));
  }

  /**
   * Opens the message `step` rows below, or above when negative. Also moves the
   * focus to the list, because a clicked email keeps the arrow and Delete keys.
   */
  function openNearby(step: number) {
    const ids = messages.data?.map(({ id }) => id) ?? [];
    const current = selectedId === null ? -1 : ids.indexOf(selectedId);
    const next = ids[Math.max(0, current + step)];
    if (next !== undefined) setSelectedId(next);
    document.getElementById(MESSAGE_LIST_ID)?.focus();
  }

  useMenuCommands({
    "larger-text": () => setTextSize(stepTextSize(textSize, 1)),
    "smaller-text": () => setTextSize(stepTextSize(textSize, -1)),
    "normal-text": () => setTextSize("normal"),
    // The mail is not on screen while Settings is open.
    ...(!settingsSection && {
      "previous-message": () => openNearby(-1),
      "next-message": () => openNearby(1),
      "toggle-read": toggleRead,
      "delete-message": deleteFromEmail,
      "mark-all-read": () => run(() => markAllRead(mailboxId)),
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
    setSelectedId(nearestMessage(before.ids, selectedId, remaining));
  }, [messages.data, listKey, selectedId, queryClient]);

  function selectMailbox(id: number | null) {
    setMailboxId(id);
    setSelectedId(null);
  }

  if (settingsSection) {
    return (
      <SettingsPage
        initialSection={settingsSection}
        sidebarWidth={mailboxesWidth}
        textSize={textSize}
        onTextSizeChange={setTextSize}
        font={font}
        onFontChange={setFont}
        onShowAbout={onShowAbout}
        onClose={() => setSettingsSection(null)}
      />
    );
  }

  const error =
    mailboxes.error ?? messages.error ?? action.error ?? saveFromMenu.error;
  const mailbox = mailboxes.data?.find(({ id }) => id === mailboxId);
  const mailboxName = mailbox?.name ?? "All mail";
  const hasUnread = (mailbox ? [mailbox] : (mailboxes.data ?? [])).some(
    ({ unread }) => unread > 0,
  );

  return (
    <div className="flex h-screen overflow-hidden select-none">
      <aside
        style={{ width: mailboxesWidth }}
        className="flex max-w-[25%] shrink-0 flex-col pt-2"
      >
        {!IS_WINDOWS && <DragStrip />}
        <MailboxList
          mailboxes={mailboxes.data ?? []}
          selectedId={mailboxId}
          onSelect={selectMailbox}
          onShowMenu={(mailbox) => void showMailboxMenu(mailbox, run)}
        />
        <footer className="flex h-10 shrink-0 items-center justify-between gap-2 pr-2.5 pl-4 text-xs text-muted-foreground">
          <ServerStatus />
          <div className="ml-auto flex shrink-0">
            <Button
              variant="ghost"
              size="icon"
              aria-label="Connect a project"
              title="Connect a project"
              onClick={() => setSettingsSection("connect")}
            >
              <Plug aria-hidden />
            </Button>
            <Button
              variant="ghost"
              size="icon"
              aria-label="Settings"
              title={`Settings (${KEYS.settings})`}
              onClick={() => setSettingsSection("general")}
            >
              <Settings aria-hidden />
            </Button>
          </div>
        </footer>
      </aside>
      <PaneDivider
        label="Resize mailboxes"
        width={mailboxesWidth}
        onResize={setMailboxesWidth}
        {...MAILBOXES}
      />
      <div className="my-2 mr-2 flex min-w-0 flex-1 flex-col overflow-hidden rounded-xl border bg-background">
        <ServerProblem />
        <FailedSends />
        <div className="flex min-h-0 flex-1">
          {mailboxes.data?.length === 0 ? (
            <FirstRun />
          ) : (
            <>
              <section
                style={{ width: messagesWidth }}
                className="flex max-w-[40%] shrink-0 flex-col"
              >
                <ListHeader
                  key={searchKey}
                  mailbox={mailbox}
                  mailboxName={mailboxName}
                  hasUnread={hasUnread}
                  search={search}
                  onSearch={setSearch}
                  run={run}
                />
                {mailbox?.name === NO_PROJECT && (
                  <p className="pr-4 pb-2 pl-7 text-xs text-muted-foreground">
                    Sent without a username. Set MAIL_USERNAME in a project to
                    give it its own mailbox.
                  </p>
                )}
                {error && (
                  <p
                    role="alert"
                    className="py-2 pr-4 pl-7 text-sm wrap-anywhere text-destructive"
                  >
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
                      void showMessageMenu(message, run, saveFromMenu.mutate)
                    }
                    showMailbox={mailboxId === null}
                    run={run}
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
              <main className="flex min-w-0 flex-1 flex-col overflow-y-auto border-l">
                <MessagePane
                  id={selectedId}
                  onDelete={(id) => run(() => deleteMessage(id))}
                />
              </main>
            </>
          )}
        </div>
      </div>
    </div>
  );
}

function FirstRun() {
  return (
    <main className="flex min-w-0 flex-1 flex-col">
      <DragStrip />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto max-w-lg space-y-6 px-6 pb-12">
          <div className="space-y-1">
            <h1 className="text-lg font-semibold">
              Connect your first project
            </h1>
            <p className="text-sm text-muted-foreground">
              Mail that your project sends to Mailwerk appears here. It is never
              delivered to anyone.
            </p>
          </div>
          <ConnectProject />
        </div>
      </div>
    </main>
  );
}
