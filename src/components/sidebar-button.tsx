import type { ComponentProps } from "react";
import type { LucideIcon } from "lucide-react";
import { cn } from "@/lib/utils";

interface SidebarButtonProps extends ComponentProps<"button"> {
  icon: LucideIcon;
  selected?: boolean;
}

export function SidebarButton({
  icon: Icon,
  selected = false,
  children,
  ...props
}: SidebarButtonProps) {
  return (
    <button
      type="button"
      aria-current={selected || undefined}
      className={cn(
        "flex h-8 w-full items-center gap-2 rounded-md px-2 text-left text-sm outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring",
        selected && "bg-accent font-medium",
      )}
      {...props}
    >
      <Icon aria-hidden className="size-4 shrink-0 text-muted-foreground" />
      {children}
    </button>
  );
}
