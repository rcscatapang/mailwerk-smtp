import { useMutation } from "@tanstack/react-query";
import { Paperclip } from "lucide-react";
import { Button } from "@/components/ui/button";
import { formatSize } from "@/lib/format";
import { saveAttachment, type Message } from "@/lib/tauri";

/** Clicking an attachment asks where to save it. Mailwerk never opens one. */
export function AttachmentRow({ message }: { message: Message }) {
  const save = useMutation({
    mutationFn: (part: number) => saveAttachment(message.id, part),
  });
  if (message.attachments.length === 0) return null;

  return (
    <section aria-label="Attachments" className="border-b px-4 py-2">
      <ul className="flex max-h-24 flex-wrap gap-1.5 overflow-y-auto">
        {message.attachments.map(({ part, name, contentType, size }) => (
          <li key={part} className="max-w-full">
            <Button
              variant="outline"
              size="sm"
              className="h-7 max-w-full gap-1.5 px-2 text-xs"
              title={`Save ${name} (${contentType})`}
              disabled={save.isPending}
              onClick={() => save.mutate(part)}
            >
              <Paperclip aria-hidden className="size-3" />
              <span className="min-w-0 truncate">{name}</span>
              <span className="max-w-32 shrink-0 truncate font-normal text-muted-foreground">
                {contentType}
              </span>
              <span className="shrink-0 font-normal text-muted-foreground">
                {formatSize(size)}
              </span>
            </Button>
          </li>
        ))}
      </ul>
      {save.isError && (
        <p role="alert" className="pt-1.5 text-xs text-destructive">
          {String(save.error)}
        </p>
      )}
    </section>
  );
}
