import { useCallback, useState } from "react";
import { AboutDialog } from "@/components/about-dialog";
import { MailWindow } from "@/components/mail-window";
import { useTauriEvent } from "@/hooks/use-tauri-event";
import { onShowAbout } from "@/lib/tauri";

export default function App() {
  const [showAbout, setShowAbout] = useState(false);
  const openAbout = useCallback(() => setShowAbout(true), []);
  useTauriEvent(useCallback(() => onShowAbout(openAbout), [openAbout]));

  return (
    <>
      <MailWindow onShowAbout={openAbout} />
      {showAbout && <AboutDialog onClose={() => setShowAbout(false)} />}
    </>
  );
}
