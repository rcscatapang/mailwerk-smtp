import type { ComponentProps, ReactNode } from "react";
import { cn } from "@/lib/utils";

interface SidebarButtonProps extends ComponentProps<"button"> {
  icon: ReactNode;
  selected?: boolean;
}

export function SidebarButton({
  icon,
  selected = false,
  children,
  ...props
}: SidebarButtonProps) {
  return (
    <button
      type="button"
      aria-current={selected || undefined}
      className={cn(
        "flex h-8 w-full items-center gap-2 rounded-full px-2.5 text-left text-sm outline-none hover:bg-foreground/4 focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset",
        selected && "bg-foreground/8 font-medium hover:bg-foreground/8",
      )}
      {...props}
    >
      <span
        aria-hidden
        className="grid size-4 shrink-0 place-items-center text-muted-foreground [&_svg]:size-4"
      >
        {icon}
      </span>
      {children}
    </button>
  );
}
