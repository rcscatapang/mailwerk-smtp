/** Only Chromium has it, so it is `undefined` on macOS. */
export interface UserAgentData {
  getHighEntropyValues(
    hints: ["platformVersion"],
  ): Promise<{ platformVersion: string }>;
}

declare global {
  interface Navigator {
    readonly userAgentData?: UserAgentData;
  }
}

/** Windows 11 reports 13 or later, and Windows 10 reports 10 or earlier. */
const WINDOWS_11 = 13;

/**
 * Whether the system draws the window effects in `tauri.conf.json`. Windows 10
 * has no Mica, and would show the desktop through the sidebar.
 */
export async function hasGlass(
  userAgentData: UserAgentData | undefined,
): Promise<boolean> {
  if (!userAgentData) return true;
  const { platformVersion } = await userAgentData.getHighEntropyValues([
    "platformVersion",
  ]);
  return parseInt(platformVersion) >= WINDOWS_11;
}
