import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Monitor, Smartphone } from "lucide-react";
import { CopyButton } from "@/components/copy-button";
import { LinksView } from "@/components/links-view";
import { SourceText } from "@/components/source-text";
import { Button } from "@/components/ui/button";
import { useMenuCommands } from "@/hooks/use-menu-commands";
import { useSettings } from "@/hooks/use-settings";
import { useStoredState } from "@/hooks/use-stored-state";
import { getRawSource, type Header, type Message } from "@/lib/tauri";
import { cn } from "@/lib/utils";

type View = "preview" | "text" | "html" | "headers" | "raw" | "links";

const VIEWS: { id: View; label: string; shortcut: string }[] = [
  { id: "preview", label: "Preview", shortcut: "1" },
  { id: "text", label: "Text", shortcut: "2" },
  { id: "html", label: "HTML", shortcut: "3" },
  { id: "headers", label: "Headers", shortcut: "4" },
  { id: "raw", label: "Raw", shortcut: "5" },
  { id: "links", label: "Links", shortcut: "6" },
];

type Device = "desktop" | "mobile";

const DEVICES = [
  { id: "desktop", label: "Desktop width", icon: Monitor },
  { id: "mobile", label: "Mobile width, 375 pixels", icon: Smartphone },
] as const;

function isDevice(value: unknown): value is Device {
  return value === "desktop" || value === "mobile";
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
      return true;
    case "links":
      return message.links.length > 0;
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
  const available = VIEWS.filter((view) => hasContent(message, view.id));
  const current = available.find((view) => view.id === chosen) ?? available[0];

  function choose(view: View) {
    if (hasContent(message, view)) setChosen(view);
  }

  function switchWidth() {
    if (current?.id !== "preview") return;
    setDevice(device === "desktop" ? "mobile" : "desktop");
  }

  useMenuCommands({
    "view-preview": () => choose("preview"),
    "view-text": () => choose("text"),
    "view-html": () => choose("html"),
    "view-headers": () => choose("headers"),
    "view-raw": () => choose("raw"),
    "view-links": () => choose("links"),
    "switch-preview-width": switchWidth,
  });

  return (
    <>
      <div className="flex h-10 shrink-0 items-center border-b pr-2.5">
        <div
          role="group"
          aria-label="View"
          className="flex h-full min-w-0 flex-1 items-center gap-1 overflow-x-auto px-2 [&::-webkit-scrollbar]:hidden"
        >
          {VIEWS.map((view) => (
            <button
              key={view.id}
              type="button"
              aria-pressed={view === current}
              disabled={!available.includes(view)}
              title={`${view.label} (⌘${view.shortcut})`}
              onClick={() => setChosen(view.id)}
              className={cn(
                "h-7 shrink-0 rounded-md px-2 text-sm text-muted-foreground outline-none hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-40",
                view === current && "bg-accent text-foreground",
              )}
            >
              {view.label}
            </button>
          ))}
        </div>
        {current?.id === "preview" && (
          <div
            role="group"
            aria-label="Preview width"
            className="flex shrink-0 gap-1"
          >
            {DEVICES.map(({ id, label, icon: Icon }) => (
              <Button
                key={id}
                variant="ghost"
                size="icon"
                className="aria-pressed:bg-accent"
                aria-label={label}
                title={`${label} (⇧⌘M)`}
                aria-pressed={id === device}
                onClick={() => setDevice(id)}
              >
                <Icon aria-hidden />
              </Button>
            ))}
          </div>
        )}
      </div>
      <ViewContent
        key={`${message.id}-${current?.id}`}
        message={message}
        view={current?.id ?? "raw"}
        device={device}
      />
    </>
  );
}

interface ViewContentProps {
  message: Message;
  view: View;
  device: Device;
}

function ViewContent({ message, view, device }: ViewContentProps) {
  switch (view) {
    case "preview":
      return <Preview id={message.id} device={device} />;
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
  }
}

function Preview({ id, device }: { id: number; device: Device }) {
  const settings = useSettings();
  if (!settings.data) return null;

  // The sandbox has no script permission. `allow-popups` only lets a link that
  // opens a new tab reach the app, which opens it in the browser.
  return (
    <div className="flex min-h-0 flex-1 justify-center bg-muted">
      <iframe
        key={String(settings.data.remoteContent)}
        title="Email preview"
        sandbox="allow-popups"
        // `preview.rs` lets the frame open only an address with this query.
        src={`preview://localhost/${id}/?frame`}
        className={cn(
          "h-full bg-white [color-scheme:light]",
          // Pixels, because the email must not follow the app's text size.
          device === "mobile" ? "w-[375px] ring-1 ring-border" : "w-full",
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
      <dl className="grid grid-cols-[minmax(6rem,max-content)_1fr] gap-x-4 gap-y-1.5 p-4 pr-28 text-xs select-text">
        {headers.map((header, index) => (
          <div key={index} className="contents">
            <dt className="text-muted-foreground">{header.name}</dt>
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
