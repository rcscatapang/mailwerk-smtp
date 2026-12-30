import { IS_WINDOWS } from "@/lib/platform";

export type Font = "system" | "rounded" | "mono";

/**
 * Fonts that the system includes, so the app ships and downloads none. Windows
 * has no rounded font.
 */
export const FONT_FAMILIES: Record<Font, string> = {
  system: "system-ui, sans-serif",
  rounded: "ui-rounded, system-ui, sans-serif",
  mono: "ui-monospace, monospace",
};

export function isFont(value: unknown): value is Font {
  if (value === "rounded") return !IS_WINDOWS;
  return value === "system" || value === "mono";
}
