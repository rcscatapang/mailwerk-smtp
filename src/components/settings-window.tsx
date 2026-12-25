import type { ReactNode } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { PortForm } from "@/components/port-form";
import { useServerState } from "@/hooks/use-server-state";
import { serverProblem } from "@/lib/server-problem";
import { getLaunchAtLogin, setLaunchAtLogin } from "@/lib/tauri";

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
  const error = change.error ?? enabled.error;

  return (
    <>
      <label className="flex items-center gap-2 text-sm">
        <input
          type="checkbox"
          className="size-4 accent-primary"
          checked={enabled.data ?? false}
          disabled={!enabled.isSuccess || change.isPending}
          onChange={(event) => change.mutate(event.target.checked)}
        />
        Launch Mailwerk at login
      </label>
      {error && (
        <p role="alert" className="text-sm text-destructive">
          {String(error)}
        </p>
      )}
    </>
  );
}
