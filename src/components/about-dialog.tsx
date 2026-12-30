import { useEffect, useRef } from "react";
import { useQuery } from "@tanstack/react-query";
import { MailwerkLockup } from "@/components/mailwerk-wordmark";
import { IS_WINDOWS } from "@/lib/platform";
import { getAppVersion } from "@/lib/tauri";

/** Opens when it mounts. Escape or a click outside closes it. */
export function AboutDialog({ onClose }: { onClose: () => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  const version = useQuery({
    queryKey: ["app-version"],
    queryFn: getAppVersion,
  });

  useEffect(() => {
    if (!ref.current?.open) ref.current?.showModal();
  }, []);

  // The page behind it must not close Settings or delete the open message.
  useEffect(() => {
    const stop = (event: KeyboardEvent) => event.stopPropagation();
    window.addEventListener("keydown", stop, { capture: true });
    return () =>
      window.removeEventListener("keydown", stop, { capture: true });
  }, []);

  return (
    <dialog
      ref={ref}
      aria-labelledby="about-title"
      onClose={onClose}
      onClick={(event) => {
        // The content covers the dialog, so only the backdrop is the dialog.
        if (event.target === event.currentTarget) event.currentTarget.close();
      }}
      className="m-auto w-80 rounded-xl border bg-popover text-popover-foreground shadow-lg outline-none select-none backdrop:bg-black/40"
    >
      <div className="space-y-4 p-6 text-center">
        <div className="space-y-1">
          <h2 id="about-title" className="flex justify-center pb-1">
            <MailwerkLockup />
          </h2>
          <p className="text-sm text-muted-foreground">
            Catches email from local development, in your{" "}
            {IS_WINDOWS ? "system tray" : "menu bar"}.
          </p>
        </div>
        <p className="flex justify-between rounded-md bg-foreground/6 px-3 py-2 text-sm">
          <span className="text-muted-foreground">Version</span>
          <span className="select-text">
            {version.error ? String(version.error) : version.data}
          </span>
        </p>
      </div>
    </dialog>
  );
}
