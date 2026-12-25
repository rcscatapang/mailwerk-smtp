import type { ReactNode } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ConnectProject } from "@/components/connect-project";
import { NumberForm } from "@/components/number-form";
import { PortForm } from "@/components/port-form";
import { useServerState } from "@/hooks/use-server-state";
import { useSettings } from "@/hooks/use-settings";
import { serverProblem } from "@/lib/server-problem";
import {
  getLaunchAtLogin,
  setLaunchAtLogin,
  updateSettings,
} from "@/lib/tauri";

/** The largest number the core can store. */
const MAX_MESSAGE_LIMIT = 4_294_967_295;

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
      <Section title="Connect a project">
        <ConnectProject />
      </Section>
      <Section title="Preview">
        <SettingSwitch
          name="remoteContent"
          label="Load remote images and fonts"
          hint="Turn this off to preview mail without any network request."
        />
      </Section>
      <Section title="Notifications">
        <SettingSwitch
          name="notifications"
          label="Notify when mail arrives"
          hint="To mute one mailbox, right-click it in the main window."
        />
      </Section>
      <Section title="Storage">
        <MessageLimit />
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

interface SettingSwitchProps {
  name: "notifications" | "remoteContent";
  label: string;
  hint?: string;
}

function SettingSwitch({ name, label, hint }: SettingSwitchProps) {
  const settings = useSettings();
  const change = useMutation({ mutationFn: updateSettings });

  return (
    <CheckboxSetting
      label={label}
      hint={hint}
      checked={settings.data?.[name]}
      disabled={change.isPending}
      onChange={(value) =>
        settings.data && change.mutate({ ...settings.data, [name]: value })
      }
      error={change.error ?? settings.error}
    />
  );
}

function MessageLimit() {
  const settings = useSettings();
  const change = useMutation({ mutationFn: updateSettings });
  if (!settings.data) return null;
  const { messageLimit } = settings.data;

  return (
    <>
      <p className="text-sm text-muted-foreground">
        Each mailbox keeps its newest {messageLimit.toLocaleString()}{" "}
        {messageLimit === 1 ? "message" : "messages"}. Older ones are deleted.
      </p>
      <NumberForm
        key={messageLimit}
        label="Messages to keep"
        buttonLabel="Save"
        initial={messageLimit}
        min={1}
        max={MAX_MESSAGE_LIMIT}
        isPending={change.isPending}
        problem={change.error && String(change.error)}
        onSubmit={(messageLimit) =>
          change.mutate({ ...settings.data, messageLimit })
        }
      />
    </>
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
