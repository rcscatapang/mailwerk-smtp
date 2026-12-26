import { CopyButton } from "@/components/copy-button";

/** Drawing more text than this makes the window freeze. */
const MAX_SHOWN = 500_000;

/** Text exactly as given, with a button that copies all of it. */
export function SourceText({ label, text }: { label: string; text: string }) {
  const shown = text.slice(0, MAX_SHOWN);

  return (
    <div className="relative flex min-h-0 flex-1 flex-col">
      <CopyButton text={text} className="absolute top-2 right-4" />
      <pre
        tabIndex={0}
        aria-label={label}
        className="min-h-0 flex-1 overflow-auto p-4 pr-28 font-mono text-xs break-words whitespace-pre-wrap outline-none select-text focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset"
      >
        {shown}
      </pre>
      {shown.length < text.length && (
        <p className="border-t px-4 py-2 text-xs text-muted-foreground">
          Only the first {MAX_SHOWN.toLocaleString()} of{" "}
          {text.length.toLocaleString()} characters are shown. Copy to get all
          of them.
        </p>
      )}
    </div>
  );
}
