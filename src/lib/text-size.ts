export type TextSize = "small" | "normal" | "large";

/** The root font size in pixels. Every size in the UI is relative to it. */
export const ROOT_FONT_SIZES: Record<TextSize, number> = {
  small: 15,
  normal: 16,
  large: 18,
};

/** The size `step` places larger, or smaller when negative, if there is one. */
export function stepTextSize(size: TextSize, step: number): TextSize {
  const sizes: TextSize[] = ["small", "normal", "large"];
  return sizes[sizes.indexOf(size) + step] ?? size;
}

export function isTextSize(value: unknown): value is TextSize {
  return value === "small" || value === "normal" || value === "large";
}
