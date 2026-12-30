import { useEffect, useId, useState, type ReactNode } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Bot,
  ChevronLeft,
  Info,
  Keyboard,
  Monitor,
  Moon,
  Plug,
  SlidersHorizontal,
  Sun,
  type LucideIcon,
} from "lucide-react";
import { AgentSetup } from "@/components/agent-setup";
import { ConnectProject } from "@/components/connect-project";
import { NumberForm } from "@/components/number-form";
import { PortForm } from "@/components/port-form";
import { SidebarButton } from "@/components/sidebar-button";
import { DragStrip } from "@/components/drag-strip";
import { useAgentAccess, useAgentAccessChange } from "@/hooks/use-agent-access";
import { useJustDone } from "@/hooks/use-just-done";
import { useServerState } from "@/hooks/use-server-state";
import { useSettings } from "@/hooks/use-settings";
import { IS_WINDOWS } from "@/lib/platform";
import { serverProblem } from "@/lib/server-problem";
import { SHORTCUT_GROUPS } from "@/lib/shortcuts";
import { isFont, type Font } from "@/lib/font";
import type { TextSize } from "@/lib/text-size";
import {
  getLaunchAtLogin,
  setAgentAccess,
  setLaunchAtLogin,
  updateSettings,
  type Appearance,
} from "@/lib/tauri";

/** The largest number the core can store. */
const MAX_MESSAGE_LIMIT = 4_294_967_295;

export type SettingsSection = "general" | "shortcuts" | "connect" | "agent";

const SECTIONS: { id: SettingsSection; label: string; icon: ReactNode }[] = [
  { id: "general", label: "General", icon: <SlidersHorizontal /> },
  { id: "shortcuts", label: "Shortcuts", icon: <Keyboard /> },
  { id: "connect", label: "Connect a project", icon: <Plug /> },
  { id: "agent", label: "Connect an agent", icon: <Bot /> },
];

interface Choice<T extends string> {
  value: T;
  label: string;
  icon?: LucideIcon;
}

const APPEARANCES: Choice<Appearance>[] = [
  { value: "system", label: "System", icon: Monitor },
  { value: "light", label: "Light", icon: Sun },
  { value: "dark", label: "Dark", icon: Moon },
];

const TEXT_SIZES: Choice<TextSize>[] = [
  { value: "small", label: "Small" },
  { value: "normal", label: "Normal" },
  { value: "large", label: "Large" },
];

const ALL_FONTS: Choice<Font>[] = [
  { value: "system", label: "System" },
  { value: "rounded", label: "Rounded" },
  { value: "mono", label: "Mono" },
];
const FONTS = ALL_FONTS.filter(({ value }) => isFont(value));

interface SettingsPageProps {
  initialSection: SettingsSection;
  sidebarWidth: number;
  textSize: TextSize;
  onTextSizeChange: (size: TextSize) => void;
  font: Font;
  onFontChange: (font: Font) => void;
  onShowAbout: () => void;
  onClose: () => void;
}

/** Escape closes it. */
export function SettingsPage({
  initialSection,
  sidebarWidth,
  textSize,
  onTextSizeChange,
  font,
  onFontChange,
  onShowAbout,
  onClose,
}: SettingsPageProps) {
  const [section, setSection] = useState(initialSection);

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") onClose();
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose]);

  return (
    <div className="flex h-screen overflow-hidden select-none">
      <nav
        aria-label="Settings"
        style={{ width: sidebarWidth }}
        className="flex max-w-[25%] min-w-max shrink-0 flex-col pt-2"
      >
        {!IS_WINDOWS && <DragStrip />}
        <div className="min-h-0 flex-1 space-y-4 overflow-y-auto px-2 pb-2.5">
          <SidebarButton
            icon={<ChevronLeft />}
            title="Back (Esc)"
            onClick={onClose}
          >
            <span className="truncate">Back to mail</span>
          </SidebarButton>
          <ul className="space-y-0.5">
            {SECTIONS.map(({ id, label, icon }) => (
              <li key={id}>
                <SidebarButton
                  icon={icon}
                  selected={id === section}
                  onClick={() => setSection(id)}
                >
                  <span className="truncate" title={label}>
                    {label}
                  </span>
                </SidebarButton>
              </li>
            ))}
          </ul>
        </div>
        <div className="shrink-0 px-2 py-2.5">
          <SidebarButton icon={<Info />} onClick={onShowAbout}>
            <span className="truncate">About Mailwerk</span>
          </SidebarButton>
        </div>
      </nav>
      {/* The space for a scrollbar is always kept, so that every section is
          centered in the same place. */}
      <main className="my-2 mr-2 min-w-0 flex-1 overflow-y-auto rounded-xl border bg-background [scrollbar-gutter:stable]">
        <header
          data-tauri-drag-region="deep"
          className="sticky top-0 z-10 bg-background"
        >
          <h1 className="mx-auto flex h-13 max-w-2xl items-center px-6 text-base font-semibold">
            {SECTIONS.find(({ id }) => id === section)?.label}
          </h1>
        </header>
        <div className="mx-auto max-w-2xl px-6 pt-3 pb-6">
          {section === "general" && (
            <div className="space-y-6">
              <SettingsError />
              <SettingGroup>
                <AppearanceSetting />
                <ChoiceRow
                  label="Text size"
                  hint="Email previews keep their own size."
                  choices={TEXT_SIZES}
                  value={textSize}
                  onChange={onTextSizeChange}
                />
                <ChoiceRow
                  label="Font"
                  hint="Email previews keep their own fonts."
                  choices={FONTS}
                  value={font}
                  onChange={onFontChange}
                />
                <LaunchAtLogin />
                <SettingSwitch
                  name="freeMemoryOnClose"
                  label="Use less memory when the window is closed"
                  hint="Mailwerk keeps catching mail in the background. The window takes a little longer to open again."
                />
              </SettingGroup>
              <SettingGroup title="Mail">
                <SettingSwitch
                  name="notifications"
                  label="Notify when mail arrives"
                  hint="To mute one mailbox, right-click it in the mailbox list."
                />
                <SettingSwitch
                  name="remoteContent"
                  label="Load remote images and fonts"
                  hint="Turn this off to preview mail without any network request."
                />
                <MessageLimit />
              </SettingGroup>
              <SettingGroup title="Server">
                <ServerPort />
              </SettingGroup>
            </div>
          )}
          {section === "shortcuts" && <Shortcuts />}
          {section === "connect" && <ConnectProject />}
          {section === "agent" && <ConnectAgent />}
        </div>
      </main>
    </div>
  );
}

interface SettingGroupProps {
  title?: string;
  children: ReactNode;
}

function SettingGroup({ title, children }: SettingGroupProps) {
  return (
    <section className="space-y-2">
      {title && <h2 className="text-sm font-semibold">{title}</h2>}
      <div className="rounded-xl bg-muted py-1">{children}</div>
    </section>
  );
}

interface SettingRowProps {
  label: string;
  hint?: string;
  /** The ID of the control in `children`. */
  controlId?: string;
  error?: unknown;
  children: ReactNode;
}

function SettingRow({
  label,
  hint,
  controlId,
  error,
  children,
}: SettingRowProps) {
  return (
    <div className="px-4 py-3 text-sm">
      <div className="flex min-h-7 items-center justify-between gap-6">
        <div className="min-w-0">
          <label htmlFor={controlId}>{label}</label>
          {hint && <p className="text-xs text-muted-foreground">{hint}</p>}
        </div>
        {/* A form's button goes left of its field, so that the field lines up
            with the other controls. */}
        <div className="max-w-[60%] shrink-0 [&_button[type=submit]]:order-first">
          {children}
        </div>
      </div>
      {error != null && (
        <p role="alert" className="pt-1.5 text-destructive">
          {String(error)}
        </p>
      )}
    </div>
  );
}

/** Shown once, because every row reads the same settings. */
function SettingsError() {
  const { error } = useSettings();
  if (!error) return null;

  return (
    <p role="alert" className="text-sm wrap-anywhere text-destructive">
      {String(error)}
    </p>
  );
}

function AppearanceSetting() {
  const settings = useSettings();
  const change = useMutation({ mutationFn: updateSettings });

  return (
    <ChoiceRow
      label="Appearance"
      choices={APPEARANCES}
      value={settings.data?.appearance}
      disabled={change.isPending}
      onChange={(appearance) =>
        settings.data && change.mutate({ ...settings.data, appearance })
      }
      error={change.error}
    />
  );
}

interface ChoiceRowProps<T extends string> {
  label: string;
  hint?: string;
  choices: Choice<T>[];
  /** `undefined` while the value loads. */
  value: T | undefined;
  disabled?: boolean;
  onChange: (value: T) => void;
  error?: unknown;
}

function ChoiceRow<T extends string>({
  label,
  hint,
  choices,
  value: chosen,
  disabled = false,
  onChange,
  error,
}: ChoiceRowProps<T>) {
  const name = useId();

  return (
    <SettingRow label={label} hint={hint} error={error}>
      <div
        role="radiogroup"
        aria-label={label}
        className="grid h-7 w-64 auto-cols-fr grid-flow-col rounded-md bg-foreground/6 p-0.5"
      >
        {choices.map(({ value, label, icon: Icon }) => (
          <label
            key={value}
            className="relative flex items-center justify-center gap-1.5 rounded-sm text-muted-foreground has-checked:bg-background has-checked:text-foreground has-checked:shadow-xs dark:has-checked:bg-foreground/15 has-focus-visible:ring-2 has-focus-visible:ring-ring"
          >
            <input
              type="radio"
              name={name}
              className="sr-only"
              checked={value === chosen}
              disabled={chosen === undefined || disabled}
              onChange={() => onChange(value)}
            />
            {Icon && <Icon aria-hidden className="size-3.5" />}
            {label}
          </label>
        ))}
      </div>
    </SettingRow>
  );
}

function ServerPort() {
  const id = useId();
  const server = useServerState();
  if (!server) return null;

  return (
    <SettingRow
      label="Port"
      hint={
        serverProblem(server) ??
        `Mailwerk is listening on 127.0.0.1:${server.port}.`
      }
      controlId={id}
    >
      <PortForm id={id} server={server} />
    </SettingRow>
  );
}

function Shortcuts() {
  return (
    <div className="space-y-6">
      {SHORTCUT_GROUPS.map(({ title, shortcuts }) => (
        <SettingGroup key={title} title={title}>
          {shortcuts.map(({ label, keys }) => (
            <div
              key={label}
              className="flex items-center justify-between gap-6 px-4 py-2 text-sm"
            >
              <span>{label}</span>
              <span className="flex shrink-0 gap-1">
                {keys.map((key) => (
                  <kbd
                    key={key}
                    className="min-w-6 rounded-sm bg-foreground/6 px-1.5 py-0.5 text-center font-sans text-xs text-muted-foreground"
                  >
                    {key}
                  </kbd>
                ))}
              </span>
            </div>
          ))}
        </SettingGroup>
      ))}
    </div>
  );
}

function MessageLimit() {
  const id = useId();
  const settings = useSettings();
  const change = useMutation({ mutationFn: updateSettings });
  const justSaved = useJustDone(change.data === true, change.submittedAt);
  if (!settings.data) return null;
  const { messageLimit } = settings.data;

  return (
    <SettingRow
      label="Messages to keep"
      hint="Each mailbox keeps its newest messages, up to this number. Older ones are deleted."
      controlId={id}
    >
      <NumberForm
        key={messageLimit}
        id={id}
        buttonLabel="Save"
        initial={messageLimit}
        min={1}
        max={MAX_MESSAGE_LIMIT}
        isPending={change.isPending}
        justSaved={justSaved}
        problem={change.error && String(change.error)}
        onSubmit={(messageLimit) =>
          change.mutate({ ...settings.data, messageLimit })
        }
      />
    </SettingRow>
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
    <SwitchRow
      label={
        IS_WINDOWS
          ? "Start Mailwerk when you sign in"
          : "Launch Mailwerk at login"
      }
      checked={enabled.data}
      disabled={change.isPending}
      onChange={(next) => change.mutate(next)}
      error={change.error ?? enabled.error}
    />
  );
}

function ConnectAgent() {
  const access = useAgentAccess();
  const change = useAgentAccessChange(setAgentAccess);

  return (
    <div className="space-y-6">
      <SettingGroup>
        <SwitchRow
          label="Let coding agents read your mail"
          hint="Agents on this computer can list, search, and read messages. They cannot change or delete anything."
          checked={access.data === undefined ? undefined : access.data !== null}
          disabled={change.isPending}
          onChange={(next) => change.mutate(next)}
          error={change.error ?? access.error}
        />
      </SettingGroup>
      {access.data && <AgentSetup access={access.data} />}
    </div>
  );
}

interface SettingSwitchProps {
  name: "notifications" | "remoteContent" | "freeMemoryOnClose";
  label: string;
  hint?: string;
}

function SettingSwitch({ name, label, hint }: SettingSwitchProps) {
  const settings = useSettings();
  const change = useMutation({ mutationFn: updateSettings });

  return (
    <SwitchRow
      label={label}
      hint={hint}
      checked={settings.data?.[name]}
      disabled={change.isPending}
      onChange={(value) =>
        settings.data && change.mutate({ ...settings.data, [name]: value })
      }
      error={change.error}
    />
  );
}

interface SwitchRowProps {
  label: string;
  hint?: string;
  /** `undefined` while the value loads. */
  checked: boolean | undefined;
  disabled: boolean;
  onChange: (checked: boolean) => void;
  error: unknown;
}

function SwitchRow({
  label,
  hint,
  checked,
  disabled,
  onChange,
  error,
}: SwitchRowProps) {
  const id = useId();

  return (
    <SettingRow label={label} hint={hint} controlId={id} error={error}>
      <input
        id={id}
        type="checkbox"
        role="switch"
        className="block h-5 w-9 appearance-none rounded-full bg-input p-0.5 transition-colors outline-none before:block before:size-4 before:rounded-full before:bg-white before:shadow-sm before:transition-transform checked:bg-primary checked:before:translate-x-4 checked:before:bg-primary-foreground focus-visible:ring-2 focus-visible:ring-ring"
        checked={checked ?? false}
        disabled={checked === undefined || disabled}
        onChange={(event) => onChange(event.target.checked)}
      />
    </SettingRow>
  );
}
