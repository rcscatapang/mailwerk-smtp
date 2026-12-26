import type { ReactNode } from "react";
import { Check } from "lucide-react";
import { cn } from "@/lib/utils";

const FADE =
  "col-start-1 row-start-1 transition-[opacity,scale] ease-out motion-reduce:scale-100";

interface CheckSwapProps {
  done: boolean;
  children: ReactNode;
}

/** Shows a check in place of a button's icon or label, at the same width. */
export function CheckSwap({ done, children }: CheckSwapProps) {
  const shown = "duration-200";
  const hidden = "scale-90 opacity-0 duration-150";

  return (
    <span className="relative grid place-items-center" aria-live="polite">
      <span className={cn(FADE, done ? hidden : shown)}>{children}</span>
      <Check
        aria-hidden
        className={cn(
          FADE,
          "text-green-700 dark:text-green-400",
          done ? shown : hidden,
        )}
      />
      {done && <span className="sr-only">Done</span>}
    </span>
  );
}
