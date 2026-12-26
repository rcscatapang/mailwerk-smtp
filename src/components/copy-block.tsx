import { CopyButton } from "@/components/copy-button";

interface CopyBlockProps {
  text: string;
  /** A part of `text` to show as dots. The copy button still copies it. */
  secret?: string;
}

/** Text to paste elsewhere, with a copy button. */
export function CopyBlock({ text, secret }: CopyBlockProps) {
  return (
    <div className="relative">
      <pre className="min-h-11 rounded-md border bg-muted/40 px-2.5 py-3 pr-24 font-mono text-xs wrap-anywhere whitespace-pre-wrap">
        {secret ? (
          // Not selectable, because a manual copy would hold the dots.
          text.replace(secret, "••••••••")
        ) : (
          <span className="select-text">{text}</span>
        )}
      </pre>
      <CopyButton text={text} className="absolute top-2 right-2" />
    </div>
  );
}
