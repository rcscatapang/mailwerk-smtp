import { useEffect, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Monitor, Moon, Smartphone } from "lucide-react";
import { ChecksView } from "@/components/checks-view";
import { CopyButton } from "@/components/copy-button";
import { LinksView } from "@/components/links-view";
import { SourceText } from "@/components/source-text";
import { Button } from "@/components/ui/button";
import { useMenuCommands } from "@/hooks/use-menu-commands";
import { useSettings } from "@/hooks/use-settings";
import { useStoredState } from "@/hooks/use-stored-state";
import { KEYS, viewKeys } from "@/lib/shortcuts";
import {
  getRawSource,
  previewAddress,
  type Header,
  type Message,
} from "@/lib/tauri";
import { cn } from "@/lib/utils";
import { VIEWS, type View } from "@/lib/views";

type Device = "desktop" | "mobile";

const DEVICES = [
  { id: "desktop", label: "Desktop width", icon: Monitor },
  { id: "mobile", label: "Mobile width, 375 pixels", icon: Smartphone },
] as const;

function isDevice(value: unknown): value is Device {
  return value === "desktop" || value === "mobile";
}

/** What `prefers-color-scheme` matches in the email. */
type Scheme = "light" | "dark";

function isScheme(value: unknown): value is Scheme {
  return value === "light" || value === "dark";
}

function hasContent(message: Message, view: View): boolean {
  switch (view) {
    case "text":
      return message.text !== null;
    case "preview":
    case "html":
      return message.html !== null;
    case "headers":
      return message.headers.length > 0;
    case "raw":
    case "checks":
      return true;
    case "smtp":
      return message.conversation !== null;
    case "links":
      return message.links.length > 0 || message.unsubscribeLinks.length > 0;
  }
}

/** The chosen view stays chosen for messages that do not have it. */
export function MessageViews({ message }: { message: Message }) {
  const [chosen, setChosen] = useState<View>("preview");
  const [device, setDevice] = useStoredState<Device>(
    "preview-device",
    "desktop",
    isDevice,
  );
  const [scheme, setScheme] = useStoredState<Scheme>(
    "preview-scheme",
    "light",
    isScheme,
  );
  const available = VIEWS.filter((view) => hasContent(message, view.id));
  const currentButton = useRef<HTMLButtonElement>(null);
  const current = available.find((view) => view.id === chosen) ?? available[0];

  function choose(view: View) {
    if (hasContent(message, view)) setChosen(view);
  }

  function switchWidth() {
    if (current?.id !== "preview") return;
    setDevice(device === "desktop" ? "mobile" : "desktop");
  }

  function switchScheme() {
    if (current?.id !== "preview") return;
    setScheme(scheme === "light" ? "dark" : "light");
  }

  // In a narrow window the row scrolls, and a shortcut can choose a hidden view.
  useEffect(() => {
    currentButton.current?.scrollIntoView({
      block: "nearest",
      inline: "center",
    });
  }, [current?.id]);

  const viewCommands = Object.fromEntries(
    VIEWS.map(({ id }) => [`view-${id}`, () => choose(id)]),
  );
  useMenuCommands({
    ...viewCommands,
    "switch-preview-width": switchWidth,
    "switch-preview-scheme": switchScheme,
  });

  return (
    <>
      <div className="@container mt-2 flex h-10 shrink-0 items-center pr-2.5">
        <div
          role="group"
          aria-label="View"
          // A mouse wheel only scrolls down, and this row only scrolls sideways.
          onWheel={(event) => {
            if (event.deltaX === 0) event.currentTarget.scrollLeft += event.deltaY;
          }}
          className="flex h-full min-w-0 flex-1 items-center gap-1 overflow-x-auto mask-r-from-[calc(100%-1.5rem)] pr-6 pl-2 @max-lg:gap-0 [&::-webkit-scrollbar]:hidden"
        >
          {VIEWS.map((view) => (
            <button
              key={view.id}
              ref={view === current ? currentButton : undefined}
              type="button"
              aria-pressed={view === current}
              disabled={!available.includes(view)}
              title={`${view.label} (${viewKeys(view)})`}
              onClick={() => setChosen(view.id)}
              className={cn(
                "relative h-7 shrink-0 rounded-md px-2 text-sm @max-lg:px-1.5 text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-40",
                view === current &&
                  "text-foreground after:absolute after:inset-x-2 after:bottom-0 @max-lg:after:inset-x-1.5 after:h-0.5 after:rounded-full after:bg-primary",
              )}
            >
              {view.label}
            </button>
          ))}
        </div>
        {current?.id === "preview" && (
          <div className="flex shrink-0 gap-1">
            <Button
              variant="ghost"
              size="icon"
              className="aria-pressed:text-primary"
              aria-label="Dark mode styles of the email"
              title={`Dark mode styles of the email (${KEYS.previewScheme})`}
              aria-pressed={scheme === "dark"}
              onClick={switchScheme}
            >
              <Moon aria-hidden />
            </Button>
            <div role="group" aria-label="Preview width" className="flex gap-1">
              {DEVICES.map(({ id, label, icon: Icon }) => (
                <Button
                  key={id}
                  variant="ghost"
                  size="icon"
                  className="aria-pressed:text-primary"
                  aria-label={label}
                  title={`${label} (${KEYS.previewWidth})`}
                  aria-pressed={id === device}
                  onClick={() => setDevice(id)}
                >
                  <Icon aria-hidden />
                </Button>
              ))}
            </div>
          </div>
        )}
      </div>
      {/* When this does not fit, the whole pane scrolls. */}
      <div className="flex min-h-60 flex-1 flex-col">
        <ViewContent
          key={`${message.id}-${current?.id}`}
          message={message}
          view={current?.id ?? "raw"}
          device={device}
          scheme={scheme}
        />
      </div>
    </>
  );
}

interface ViewContentProps {
  message: Message;
  view: View;
  device: Device;
  scheme: Scheme;
}

function ViewContent({ message, view, device, scheme }: ViewContentProps) {
  switch (view) {
    case "preview":
      return <Preview id={message.id} device={device} scheme={scheme} />;
    case "text":
      return <SourceText label="Text" text={message.text ?? ""} />;
    case "html":
      return <SourceText label="HTML source" text={message.html ?? ""} />;
    case "headers":
      return <Headers headers={message.headers} />;
    case "raw":
      return <RawSource id={message.id} />;
    case "links":
      return <LinksView message={message} />;
    case "checks":
      return <ChecksView message={message} />;
    case "smtp":
      return (
        <SourceText
          label="SMTP conversation"
          text={message.conversation ?? ""}
        />
      );
  }
}

interface PreviewProps {
  id: number;
  device: Device;
  scheme: Scheme;
}

function Preview({ id, device, scheme }: PreviewProps) {
  const settings = useSettings();
  if (!settings.data) return null;

  // The sandbox has no script permission. `allow-popups` only lets a link that
  // opens a new tab reach the app, which opens it in the browser.
  return (
    <div className="flex min-h-0 flex-1 justify-center px-4 pt-2 pb-4">
      <iframe
        key={String(settings.data.remoteContent)}
        title="Email preview"
        sandbox="allow-popups"
        // `preview.rs` lets the frame open only an address with this query.
        src={previewAddress(id)}
        className={cn(
          // `Canvas` is white or dark, as the scheme says.
          "h-full rounded-lg bg-[Canvas] ring-1 ring-border",
          scheme === "dark" ? "scheme-dark" : "scheme-light",
          // Pixels, because the email must not follow the app's text size.
          device === "mobile" ? "w-[375px]" : "w-full",
        )}
      />
    </div>
  );
}

function Headers({ headers }: { headers: Header[] }) {
  const text = headers.map((h) => `${h.name}: ${h.value}`).join("\n");

  return (
    <div className="relative min-h-0 flex-1 overflow-auto">
      <CopyButton text={text} className="absolute top-2 right-4" />
      <dl className="grid grid-cols-[fit-content(40%)_minmax(0,1fr)] gap-x-4 gap-y-1.5 p-4 pr-28 text-xs select-text">
        {headers.map((header, index) => (
          <div key={index} className="contents">
            <dt className="wrap-anywhere text-muted-foreground">
              {header.name}
            </dt>
            <dd className="min-w-0 font-mono break-words">{header.value}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}

function RawSource({ id }: { id: number }) {
  const raw = useQuery({
    queryKey: ["raw-source", id],
    queryFn: () => getRawSource(id),
    // Raw sources can be large, so do not keep ones that are not on screen.
    gcTime: 0,
  });

  if (raw.isError) {
    return (
      <p role="alert" className="p-4 text-sm text-destructive">
        {String(raw.error)}
      </p>
    );
  }
  if (raw.data === undefined) return null;
  return <SourceText label="Raw source" text={raw.data} />;
}
