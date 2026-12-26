export type TextSize = "small" | "normal" | "large";

/** The root font size in pixels. Every size in the UI is relative to it. */
export const ROOT_FONT_SIZES: Record<TextSize, number> = {
  small: 15,
  normal: 16,
  large: 18,
};

export function isTextSize(value: unknown): value is TextSize {
  return value === "small" || value === "normal" || value === "large";
}
