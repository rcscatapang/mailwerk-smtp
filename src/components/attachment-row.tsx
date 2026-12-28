import { useMutation } from "@tanstack/react-query";
import { Paperclip } from "lucide-react";
import { CheckSwap } from "@/components/check-swap";
import { Button } from "@/components/ui/button";
import { useJustDone } from "@/hooks/use-just-done";
import { formatSize } from "@/lib/format";
import { saveAttachment, type Message } from "@/lib/tauri";

/** With more than this, some may be out of view, so the row says how many. */
const MAX_UNCOUNTED = 3;

/** How much of the end of a name always shows, such as "-final-1.xlsx". */
const NAME_END = 14;

/** Shortens a long name in the middle, because similar names often differ at the end. */
function FileName({ name }: { name: string }) {
  const characters = Array.from(name);
  return (
    <span dir="auto" className="flex min-w-0">
      <span className="truncate whitespace-pre">
        {characters.slice(0, -NAME_END).join("")}
      </span>
      <span className="shrink-0 whitespace-pre">
        {characters.slice(-NAME_END).join("")}
      </span>
    </span>
  );
}

/** Clicking an attachment asks where to save it. Mailwerk never opens one. */
export function AttachmentRow({ message }: { message: Message }) {
  const save = useMutation({
    mutationFn: (part: number) => saveAttachment(message.id, part),
  });
  const justSaved = useJustDone(save.data === true, save.submittedAt);
  if (message.attachments.length === 0) return null;

  return (
    <section aria-label="Attachments" className="px-4 pt-3">
      <ul className="flex max-h-24 flex-wrap gap-1.5 overflow-y-auto">
        {message.attachments.length > MAX_UNCOUNTED && (
          <li className="self-center pr-1 text-xs text-muted-foreground">
            {message.attachments.length} attachments
          </li>
        )}
        {message.attachments.map(({ part, name, contentType, size }) => (
          <li key={part} className="max-w-full">
            <Button
              variant="outline"
              className="max-w-full gap-1.5 px-2 text-xs"
              title={`Save ${name} (${contentType})`}
              disabled={save.isPending}
              onClick={() => save.mutate(part)}
            >
              <CheckSwap done={justSaved && save.variables === part}>
                <Paperclip aria-hidden />
              </CheckSwap>
              <FileName name={name} />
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
