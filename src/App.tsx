import { getCurrentWindow } from "@tauri-apps/api/window";
import { MailWindow } from "@/components/mail-window";
import { SettingsWindow } from "@/components/settings-window";

export default function App() {
  return getCurrentWindow().label === "settings" ? (
    <SettingsWindow />
  ) : (
    <MailWindow />
  );
}
