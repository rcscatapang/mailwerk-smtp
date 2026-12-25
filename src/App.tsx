import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { AppLayout } from "@/components/app-layout";
import { MessageList } from "@/components/message-list";
import { ServerStatus } from "@/components/server-status";
import { Button } from "@/components/ui/button";
import { getSettings, updateSettings } from "@/lib/tauri";

export default function App() {
  const queryClient = useQueryClient();

  const settings = useQuery({
    queryKey: ["settings"],
    queryFn: getSettings,
  });

  const toggleAutostart = useMutation({
    mutationFn: updateSettings,
    onSuccess: (next) => {
      queryClient.setQueryData(["settings"], next);
    },
  });

  const autostart = settings.data?.autostart_enabled;

  return (
    <AppLayout>
      <div className="space-y-4">
        <div className="flex items-center justify-between gap-4">
          <ServerStatus />
          <Button
            className="shrink-0"
            disabled={settings.isPending || toggleAutostart.isPending}
            onClick={() =>
              toggleAutostart.mutate({ autostart_enabled: !autostart })
            }
          >
            {settings.isPending
              ? "Loading…"
              : `Launch at login: ${autostart ? "on" : "off"}`}
          </Button>
        </div>
        {(settings.isError || toggleAutostart.isError) && (
          <p role="alert" className="text-sm text-destructive">
            {String(settings.error ?? toggleAutostart.error)}
          </p>
        )}
        <MessageList />
      </div>
    </AppLayout>
  );
}
