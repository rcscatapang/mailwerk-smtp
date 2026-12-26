import { useEffect, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { CopyButton } from "@/components/copy-button";
import { LinksView } from "@/components/links-view";
import { SourceText } from "@/components/source-text";
import { useSettings } from "@/hooks/use-settings";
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
  const available = VIEWS.filter((view) => hasContent(message, view.id));
  const current = available.find((view) => view.id === chosen) ?? available[0];

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (!event.metaKey || event.shiftKey || event.altKey) return;
      const view = VIEWS.find((view) => view.shortcut === event.key);
      if (!view || !hasContent(message, view.id)) return;
      event.preventDefault();
      setChosen(view.id);
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [message]);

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
      </div>
      <ViewContent
        key={`${message.id}-${current?.id}`}
        message={message}
        view={current?.id ?? "raw"}
      />
    </>
  );
}

interface ViewContentProps {
  message: Message;
  view: View;
}

function ViewContent({ message, view }: ViewContentProps) {
  switch (view) {
    case "preview":
      return <Preview id={message.id} />;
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

function Preview({ id }: { id: number }) {
  const settings = useSettings();
  if (!settings.data) return null;

  // The sandbox has no script permission. `allow-popups` only lets a link that
  // opens a new tab reach the app, which opens it in the browser.
  return (
    <iframe
      key={String(settings.data.remoteContent)}
      title="Email preview"
      sandbox="allow-popups"
      src={`preview://localhost/${id}/`}
      className="min-h-0 w-full flex-1 bg-white [color-scheme:light]"
    />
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
