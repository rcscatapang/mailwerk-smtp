import type { ReactNode } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { PortForm } from "@/components/port-form";
import { useServerState } from "@/hooks/use-server-state";
import { useSettings } from "@/hooks/use-settings";
import { serverProblem } from "@/lib/server-problem";
import {
  getLaunchAtLogin,
  setLaunchAtLogin,
  updateSettings,
} from "@/lib/tauri";

export function SettingsWindow() {
  const server = useServerState();
  const problem = server && serverProblem(server);

  return (
    <main className="h-screen divide-y overflow-y-auto px-6">
      <h1 className="sr-only">Settings</h1>
      <Section title="Server">
        <p className="text-sm text-muted-foreground">
          {problem ??
            (server && `Mailwerk is listening on 127.0.0.1:${server.port}.`)}
        </p>
        {server && <PortForm key={server.port} port={server.port} />}
      </Section>
      <Section title="Preview">
        <RemoteContent />
      </Section>
      <Section title="Startup">
        <LaunchAtLogin />
      </Section>
    </main>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="space-y-3 py-5">
      <h2 className="text-sm font-semibold">{title}</h2>
      {children}
    </section>
  );
}

function RemoteContent() {
  const settings = useSettings();
  const change = useMutation({ mutationFn: updateSettings });
  const error = change.error ?? settings.error;

  return (
    <CheckboxSetting
      label="Load remote images and fonts"
      hint="Turn this off to preview mail without any network request."
      checked={settings.data?.remoteContent}
      disabled={change.isPending}
      onChange={(remoteContent) =>
        settings.data && change.mutate({ ...settings.data, remoteContent })
      }
      error={error}
    />
  );
}

function LaunchAtLogin() {
  const queryClient = useQueryClient();
  const enabled = useQuery({
    queryKey: ["launch-at-login"],
    queryFn: getLaunchAtLogin,
  });
  const change = useMutation({
    mutationFn: setLaunchAtLogin,
    onSuccess: (next) => queryClient.setQueryData(["launch-at-login"], next),
  });

  return (
    <CheckboxSetting
      label="Launch Mailwerk at login"
      checked={enabled.data}
      disabled={change.isPending}
      onChange={(next) => change.mutate(next)}
      error={change.error ?? enabled.error}
    />
  );
}

interface CheckboxSettingProps {
  label: string;
  hint?: string;
  /** `undefined` while the value loads. */
  checked: boolean | undefined;
  disabled: boolean;
  onChange: (checked: boolean) => void;
  error: unknown;
}

function CheckboxSetting({
  label,
  hint,
  checked,
  disabled,
  onChange,
  error,
}: CheckboxSettingProps) {
  return (
    <>
      <label className="flex items-start gap-2 text-sm">
        <input
          type="checkbox"
          className="mt-0.5 size-4 accent-primary"
          checked={checked ?? false}
          disabled={checked === undefined || disabled}
          onChange={(event) => onChange(event.target.checked)}
        />
        <span>
          {label}
          {hint && <span className="block text-muted-foreground">{hint}</span>}
        </span>
      </label>
      {error != null && (
        <p role="alert" className="text-sm text-destructive">
          {String(error)}
        </p>
      )}
    </>
  );
}
