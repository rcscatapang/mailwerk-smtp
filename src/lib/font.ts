export type Font = "system" | "rounded" | "mono";

/** Fonts that macOS includes, so the app ships and downloads none. */
export const FONT_FAMILIES: Record<Font, string> = {
  system: "system-ui, sans-serif",
  rounded: "ui-rounded, system-ui, sans-serif",
  mono: "ui-monospace, monospace",
};

export function isFont(value: unknown): value is Font {
  return value === "system" || value === "rounded" || value === "mono";
}
