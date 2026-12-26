import { NO_PROJECT } from "@/lib/tauri";
import { cn } from "@/lib/utils";

/** Neighbors differ clearly, because new mailboxes take them in this order. */
const COLORS = [
  "bg-violet-500",
  "bg-amber-500",
  "bg-teal-500",
  "bg-pink-500",
  "bg-lime-500",
  "bg-orange-500",
  "bg-cyan-500",
];

interface ProjectMarkProps {
  mailboxId: number;
  /** The mailbox's name. */
  name: string;
}

/** A square in the project's color. Mail without a project gets a gray one. */
export function ProjectMark({ mailboxId, name }: ProjectMarkProps) {
  return (
    <span
      aria-hidden
      className={cn(
        "size-2 shrink-0 rounded-[1.5px]",
        name === NO_PROJECT
          ? "bg-muted-foreground/50"
          : COLORS[mailboxId % COLORS.length],
      )}
    />
  );
}
