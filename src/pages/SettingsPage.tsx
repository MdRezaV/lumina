import { useAutosave } from "@/hooks/useAutosave";
import { useEffect, useRef, useState } from "react"
import {
  Check,
  Copy,
  Download,
  Eye,
  FileJson,
  KeyRound,
  Loader2,
  LogOut,
  Play,
  Plus,
  Power,
  RotateCw,
  Square,
  Trash2,
  Upload,
  Wifi,
} from "lucide-react"
import { decryptBackupBundle, encryptBackupBundle } from "@/lib/backupCrypto"
import { PageBody, PageHeader } from "../components/PageHeader"
import { Badge } from "../components/ui/badge"
import { Button } from "../components/ui/button"
import { Card, CardContent } from "../components/ui/card"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import {
  Field,
  FieldContent,
  FieldDescription,
  FieldGroup,
  FieldLabel,
  FieldTitle,
} from "@/components/ui/field"
import { Input } from "../components/ui/input"
import { SelectField } from "@/components/SelectField"
import { Switch } from "@/components/ui/switch"
import { api, localService } from "../lib/tauri";
import { useLumina } from "../store/useLuminaStore";
import type {
  AppSettings,
  CoreLogLevel,
  CoreType,
  CoreUpdateInfo,
  KillSwitchStatus,
  MuxProtocol,
  NetworkInfo,
  NetworkRule,
  ThemeMode,
} from "../types/lumina";

const THEME_OPTIONS: {
  id: ThemeMode;
  label: string;
  bg: string;
  card: string;
  dot: string;
}[] = [
  // The swatches preview the other themes, so they carry their own colours.
  { id: "system", label: "System", bg: "#f6f4f0", card: "#ffffff", dot: "#1e4bb8" }, // lint:ignore
  { id: "dark", label: "Graphite", bg: "#131211", card: "#1b1a18", dot: "#2563eb" }, // lint:ignore
  { id: "black", label: "Black", bg: "#000000", card: "#0d0d0c", dot: "#2563eb" }, // lint:ignore
  { id: "light", label: "Light", bg: "#f6f4f0", card: "#ffffff", dot: "#1e4bb8" }, // lint:ignore
];

const SECTIONS = [
  { id: "general", label: "General" },
  { id: "performance", label: "Performance & hardware" },
  { id: "inbound", label: "Inbound & listener" },
  { id: "connection", label: "Connection & routing" },
  { id: "dns", label: "DNS & TLS" },
  { id: "core", label: "Core engine" },
  { id: "service", label: "Service & boot" },
  { id: "security", label: "Security & login" },
];

const numericRanges: Partial<Record<keyof AppSettings, readonly [number, number]>> = {
    mixedPort: [1, 65535], httpPort: [1, 65535], clashApiPort: [1, 65535],
    tunMtu: [1280, 65535], latencyTestConcurrency: [1, 64],
    latencyTestTimeoutMs: [500, 30000], latencyTestRetries: [1, 5],
    speedTestSizeMb: [1, 50], speedTestTimeoutSecs: [5, 300],
    urlTestIntervalSecs: [30, 86400], muxMaxConnections: [1, 64],
    statsPollIntervalMs: [250, 10000], logBufferSize: [100, 2000],
    coreMemoryLimitMb: [0, 16384], coreMaxThreads: [0, 64], coreGcPercent: [20, 400],
  };
export function SettingsPage() {
  const {
    settings,
    saveSettings,
    coreInfo,
    downloadCore,
    showToast,
    authStatus,
    serviceStatus,
    appAutostart,
    serverUrl,
    updateServerUrl,
    toggleStartOnBoot,
    toggleAppAutostart,
    startLocalService,
    stopLocalService,
    restartLocalService,
    setAuthPassword,
    changeAuthPassword,
    disableAuth,
    logout,
  } = useLumina();
  const [draft, setDraft] = useState<AppSettings>(settings);
  const [downloadingCore, setDownloadingCore] = useState<CoreType | null>(null);
  const [copiedConfig, setCopiedConfig] = useState(false);
  const [previewJson, setPreviewJson] = useState<string | null>(null);
  const [serverInput, setServerInput] = useState(serverUrl);
  const [authUsername, setAuthUsername] = useState(authStatus?.username || "admin");
  const [newPassword, setNewPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [currentPassword, setCurrentPassword] = useState("");
  const [disablePassword, setDisablePassword] = useState("");
  const [authBusy, setAuthBusy] = useState(false);
  const [activeSection, setActiveSection] = useState(SECTIONS[0].id);
  const pageBodyRef = useRef<HTMLDivElement | null>(null);
  // The mark that shows the copied configuration fades on its own.
  const copiedTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const scrollToSection = (id: string) => {
    setActiveSection(id);
    const container = pageBodyRef.current;
    const target = document.getElementById(id);
    if (!container || !target) return;
    const containerRect = container.getBoundingClientRect();
    const targetRect = target.getBoundingClientRect();
    const top = Math.max(0, container.scrollTop + (targetRect.top - containerRect.top) - 16);
    container.scrollTo({ top, behavior: "auto" });
  };

  useEffect(
    () => () => {
      if (copiedTimerRef.current !== null) {
        clearTimeout(copiedTimerRef.current);
        copiedTimerRef.current = null;
      }
    },
    [],
  );

  const { schedule: queueSettings, status: saveStatus, flush: flushSettings } = useAutosave<Partial<AppSettings>>(
    saveSettings,
    (error) => showToast(String(error), "error"),
    350,
    (pending, next) => ({ ...pending, ...next }),
  );

  useEffect(() => {
    if (saveStatus === "saved") setDraft(settings);
  }, [saveStatus, settings]);

  useEffect(() => {
    setServerInput(serverUrl);
  }, [serverUrl]);

  const update = <K extends keyof AppSettings>(key: K, value: AppSettings[K], immediate = typeof value === "boolean") => {
    const range = numericRanges[key];
    const next = typeof value === "number" && range
      ? (Number.isFinite(value) && value >= range[0]
          ? Math.min(range[1], Math.round(value))
          : settings[key])
      : value;
    setDraft((prior) => ({ ...prior, [key]: value }));
    queueSettings({ [key]: next } as Partial<AppSettings>);
    if (immediate) void flushSettings();
  };

  const handleThemeSelect = (theme: ThemeMode) => update("theme", theme, true);

  const handleDownloadCore = async (coreType: CoreType, tag?: string) => {
    setDownloadingCore(coreType);
    try {
      await downloadCore(coreType, tag);
    } finally {
      setDownloadingCore(null);
    }
  };

  const handleExportConfig = async () => {
    try {
      const json = await api.exportActiveSingboxConfig();
      await navigator.clipboard.writeText(json);
      setCopiedConfig(true);
      const label =
        draft.coreType === "xray"
          ? "Xray"
          : draft.coreType === "pattCore"
            ? "PattCore"
            : draft.coreType === "leaf"
              ? "Leaf"
              : draft.coreType === "mihomo"
                ? "Mihomo"
                : draft.coreType === "concord"
                  ? "Concord"
                  : "sing-box";
      showToast(`Active ${label} JSON copied to the clipboard`, "success");
      if (copiedTimerRef.current !== null) {
        clearTimeout(copiedTimerRef.current);
      }
      copiedTimerRef.current = setTimeout(() => {
        copiedTimerRef.current = null;
        setCopiedConfig(false);
      }, 2000);
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const handlePreviewConfig = async () => {
    try {
      const json = await api.exportActiveSingboxConfig();
      setPreviewJson(json);
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const coreLabel =
    draft.coreType === "xray"
      ? "xray"
      : draft.coreType === "pattCore"
        ? "pattcore"
        : draft.coreType === "leaf"
          ? "leaf"
          : draft.coreType === "mihomo"
            ? "mihomo"
            : draft.coreType === "concord"
              ? "concord"
              : "sing-box";

  return (
    <div className="flex h-full flex-col">
      <PageHeader
        title="Settings"
        description="Appearance, DNS, TLS tricks and the proxy core."
        actions={
          <span role="status" className="flex items-center gap-1.5 text-[13px] text-muted-foreground">
            {saveStatus === "saved" && <Check className="size-3.5" strokeWidth={2.25} aria-hidden="true" />}
            {saveStatus === "saving" ? "Saving…" : saveStatus === "error" ? "Changes could not be saved" : "All saved"}
          </span>
        }
      />

      <PageBody ref={pageBodyRef}>
        <div className="mx-auto grid w-full max-w-6xl grid-cols-1 gap-6 px-4 py-6 sm:px-6 lg:grid-cols-[180px_minmax(0,1fr)]">
          {/* ------------------------------------------------ index */}
          <nav
            className="-mx-4 flex gap-2 overflow-x-auto px-4 pb-1 lg:hidden"
            aria-label="Settings sections"
          >
            {SECTIONS.map((section) => {
              const active = activeSection === section.id;
              return (
                <button
                  key={section.id}
                  type="button"
                  onClick={() => scrollToSection(section.id)}
                  aria-current={active ? "location" : undefined}
                  className={`inline-flex min-h-8 shrink-0 items-center rounded-full border px-3 text-[13px] whitespace-nowrap transition-colors ${
                    active
                      ? "border-primary bg-primary/10 font-medium text-foreground"
                      : "border-hairline text-muted-foreground hover:bg-muted hover:text-foreground"
                  }`}
                >
                  {section.label}
                </button>
              );
            })}
          </nav>

          <nav className="hidden lg:block" aria-label="Settings sections">
            <ul className="sticky top-2 flex flex-col gap-0.5">
              {SECTIONS.map((section) => {
                const active = activeSection === section.id;
                return (
                  <li key={section.id}>
                    <button
                      type="button"
                      onClick={() => scrollToSection(section.id)}
                      aria-current={active ? "location" : undefined}
                      className={`block w-full rounded-md px-2.5 py-1.5 text-left text-[13px] transition-colors ${
                        active
                          ? "bg-accent font-medium text-accent-foreground"
                          : "text-muted-foreground hover:bg-muted hover:text-foreground"
                      }`}
                    >
                      {section.label}
                    </button>
                  </li>
                );
              })}
            </ul>
          </nav>

          <div className="flex min-w-0 flex-col gap-5">
            {/* ------------------------------------------- general */}
            <Card id="general" className="gap-0 py-0 scroll-mt-4 shadow-none">
              <CardContent className="flex flex-col gap-5 p-5">
                <div>
                  <h2 className="font-heading text-base font-semibold">
                    General
                  </h2>
                  <p className="mt-0.5 text-[13px] text-muted-foreground">
                    How Lumina looks and how it behaves at startup.
                  </p>
                </div>

                <div className="flex flex-col gap-2">
                  <FieldLabel>Theme</FieldLabel>
                  <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
                    {THEME_OPTIONS.map((t) => {
                      const active = draft.theme === t.id;
                      return (
                        <button
                          key={t.id}
                          type="button"
                          aria-pressed={active}
                          onClick={() => handleThemeSelect(t.id)}
                          className={`rounded-lg border p-2 text-left transition-colors ${
                            active
                              ? "border-primary bg-primary/5"
                              : "border-hairline hover:border-hairline-strong"
                          }`}
                        >
                          <div
                            className="mb-1.5 flex h-7 w-full items-center justify-between rounded-md border border-hairline p-1.5"
                            style={{ backgroundColor: t.bg }}
                            aria-hidden="true"
                          >
                            <span
                              className="size-3.5 rounded-[4px] border border-hairline"
                              style={{ backgroundColor: t.card }}
                            />
                            <span
                              className="size-1.5 rounded-full"
                              style={{ backgroundColor: t.dot }}
                            />
                          </div>
                          <div className="text-center text-xs font-medium">
                            {t.label}
                          </div>
                        </button>
                      );
                    })}
                  </div>
                </div>

                <div className="flex flex-col divide-y divide-hairline">
                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3"
                  >
                    <FieldContent>
                      <FieldTitle>Minimize to the system tray</FieldTitle>
                      <FieldDescription>
                        Keep the interface running in the tray when the window
                        closes.
                      </FieldDescription>
                    </FieldContent>
                    <Switch
                      checked={draft.minimizeToTray}
                      onCheckedChange={(val) => update("minimizeToTray", val)}
                      aria-label="Minimize to the system tray"
                    />
                  </Field>

                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3"
                  >
                    <FieldContent>
                      <FieldTitle>Auto-connect on service startup</FieldTitle>
                      <FieldDescription>
                        Start the active tunnel as soon as luminad boots. A
                        connection that was left open is restored either way.
                      </FieldDescription>
                    </FieldContent>
                    <Switch
                      checked={draft.autoConnect}
                      onCheckedChange={(val) => update("autoConnect", val)}
                      aria-label="Auto-connect on service startup"
                    />
                  </Field>

                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3 max-sm:flex-col max-sm:items-stretch max-sm:gap-2"
                  >
                    <FieldContent>
                      <FieldTitle>Default server sort</FieldTitle>
                      <FieldDescription>
                        The order the Proxies list starts with.
                      </FieldDescription>
                    </FieldContent>
                    <SelectField
                      value={draft.proxySortBy}
                      onValueChange={(val) => update("proxySortBy", val)}
                      options={[
                        { value: "default", label: "Default" },
                        { value: "latency", label: "Latency" },
                        { value: "speed", label: "Speed" },
                        { value: "name", label: "Name" },
                      ]}
                      className="w-full sm:w-44"
                      ariaLabel="Default server sort"
                    />
                  </Field>
                </div>
              </CardContent>
            </Card>

            {/* --------------------------------------- performance */}
            <Card id="performance" className="gap-0 py-0 scroll-mt-4 shadow-none">
              <CardContent className="flex flex-col gap-5 p-5">
                <div className="flex flex-wrap items-start justify-between gap-3">
                  <div>
                    <h2 className="font-heading text-base font-semibold">
                      Performance &amp; hardware
                    </h2>
                    <p className="mt-0.5 text-[13px] text-muted-foreground">
                      Tune GPU rendering, UI animations, polling cadence, and core
                      resource limits.
                    </p>
                  </div>
                  {localService.isAvailable() && (
                    <Button
                      variant="outline"
                      size="sm"
                      onClick={() => void localService.restartApp()}
                    >
                      <RotateCw data-icon="inline-start" />
                      Restart UI
                    </Button>
                  )}
                </div>

                <div className="flex flex-col divide-y divide-hairline">
                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3"
                  >
                    <FieldContent>
                      <FieldTitle>Disable hardware acceleration</FieldTitle>
                      <FieldDescription>
                        Use software rendering instead of GPU compositing.
                        Helpful for graphics driver glitches or lowering GPU
                        memory usage. Requires restarting Lumina UI.
                      </FieldDescription>
                    </FieldContent>
                    <Switch
                      checked={draft.disableHardwareAcceleration}
                      onCheckedChange={(val) =>
                        update("disableHardwareAcceleration", val)
                      }
                      aria-label="Disable hardware acceleration"
                    />
                  </Field>

                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3"
                  >
                    <FieldContent>
                      <FieldTitle>Disable animations</FieldTitle>
                      <FieldDescription>
                        Turn off UI transitions, spinners, smooth scrolling, and
                        live graph edge animations across the app.
                      </FieldDescription>
                    </FieldContent>
                    <Switch
                      checked={draft.disableAnimations}
                      onCheckedChange={(val) => update("disableAnimations", val)}
                      aria-label="Disable animations"
                    />
                  </Field>

                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3"
                  >
                    <FieldContent>
                      <FieldTitle>Reduce transparency &amp; blur</FieldTitle>
                      <FieldDescription>
                        Disable backdrop blur effects on headers and modal
                        overlays to lower compositor and GPU load.
                      </FieldDescription>
                    </FieldContent>
                    <Switch
                      checked={draft.reduceTransparency}
                      onCheckedChange={(val) => update("reduceTransparency", val)}
                      aria-label="Reduce transparency and blur"
                    />
                  </Field>

                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3"
                  >
                    <FieldContent>
                      <FieldTitle>Live throughput chart</FieldTitle>
                      <FieldDescription>
                        Render the real-time traffic sparkline on the Home
                        dashboard. Disable to avoid periodic SVG redraws.
                      </FieldDescription>
                    </FieldContent>
                    <Switch
                      checked={draft.enableThroughputChart}
                      onCheckedChange={(val) =>
                        update("enableThroughputChart", val)
                      }
                      aria-label="Live throughput chart"
                    />
                  </Field>

                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3"
                  >
                    <FieldContent>
                      <FieldTitle>Low-power UI mode</FieldTitle>
                      <FieldDescription>
                        Throttle background polling for groups, auto-selected
                        nodes, and active connections to reduce CPU wakeups.
                      </FieldDescription>
                    </FieldContent>
                    <Switch
                      checked={draft.lowPowerMode}
                      onCheckedChange={(val) => update("lowPowerMode", val)}
                      aria-label="Low-power UI mode"
                    />
                  </Field>

                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3"
                  >
                    <FieldContent>
                      <FieldTitle>Minimal system tray updates</FieldTitle>
                      <FieldDescription>
                        Update only the tray status icon instead of rebuilding
                        the full setup menu on state changes.
                      </FieldDescription>
                    </FieldContent>
                    <Switch
                      checked={draft.minimalTrayUpdates}
                      onCheckedChange={(val) =>
                        update("minimalTrayUpdates", val)
                      }
                      aria-label="Minimal system tray updates"
                    />
                  </Field>

                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3 max-sm:flex-col max-sm:items-stretch max-sm:gap-2"
                  >
                    <FieldContent>
                      <FieldTitle>Traffic stats interval (ms)</FieldTitle>
                      <FieldDescription>
                        How often the core emits traffic counters
                        (250–10,000 ms). Higher values reduce background CPU
                        usage.
                      </FieldDescription>
                    </FieldContent>
                    <Input
                      type="number"
                      min={250}
                      max={10000}
                      step={100}
                      value={draft.statsPollIntervalMs}
                      onChange={(e) =>
                        update(
                          "statsPollIntervalMs",
                          Number(e.target.value) || 1000,
                        )
                      }
                      className="w-full font-mono tabular-nums sm:w-28"
                      aria-label="Traffic stats interval in milliseconds"
                    />
                  </Field>

                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3 max-sm:flex-col max-sm:items-stretch max-sm:gap-2"
                  >
                    <FieldContent>
                      <FieldTitle>Live log buffer size</FieldTitle>
                      <FieldDescription>
                        Maximum log lines retained in UI memory (100–2,000).
                        Lower values reduce memory footprint.
                      </FieldDescription>
                    </FieldContent>
                    <Input
                      type="number"
                      min={100}
                      max={2000}
                      step={100}
                      value={draft.logBufferSize}
                      onChange={(e) =>
                        update("logBufferSize", Number(e.target.value) || 600)
                      }
                      className="w-full font-mono tabular-nums sm:w-28"
                      aria-label="Live log buffer size"
                    />
                  </Field>

                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3 max-sm:flex-col max-sm:items-stretch max-sm:gap-2"
                  >
                    <FieldContent>
                      <FieldTitle>Core memory limit (MiB)</FieldTitle>
                      <FieldDescription>
                        Soft Go runtime memory limit (GOMEMLIMIT) for sing-box /
                        Xray. Set to 0 for unlimited. Applies on next connect.
                      </FieldDescription>
                    </FieldContent>
                    <Input
                      type="number"
                      min={0}
                      max={16384}
                      step={32}
                      value={draft.coreMemoryLimitMb}
                      onChange={(e) =>
                        update(
                          "coreMemoryLimitMb",
                          Math.max(0, Number(e.target.value) || 0),
                        )
                      }
                      className="w-full font-mono tabular-nums sm:w-28"
                      aria-label="Core memory limit in MiB"
                    />
                  </Field>

                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3 max-sm:flex-col max-sm:items-stretch max-sm:gap-2"
                  >
                    <FieldContent>
                      <FieldTitle>Core max CPU threads</FieldTitle>
                      <FieldDescription>
                        Maximum OS threads (GOMAXPROCS) the proxy core may use.
                        Set to 0 to use all available cores.
                      </FieldDescription>
                    </FieldContent>
                    <Input
                      type="number"
                      min={0}
                      max={64}
                      value={draft.coreMaxThreads}
                      onChange={(e) =>
                        update(
                          "coreMaxThreads",
                          Math.max(0, Number(e.target.value) || 0),
                        )
                      }
                      className="w-full font-mono tabular-nums sm:w-28"
                      aria-label="Core max CPU threads"
                    />
                  </Field>

                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3 max-sm:flex-col max-sm:items-stretch max-sm:gap-2"
                  >
                    <FieldContent>
                      <FieldTitle>Core GC target (%)</FieldTitle>
                      <FieldDescription>
                        Go garbage collector target percentage (20–400, default
                        100). Lower values save RAM; higher values reduce GC
                        pauses.
                      </FieldDescription>
                    </FieldContent>
                    <Input
                      type="number"
                      min={20}
                      max={400}
                      step={10}
                      value={draft.coreGcPercent}
                      onChange={(e) =>
                        update("coreGcPercent", Number(e.target.value) || 100)
                      }
                      className="w-full font-mono tabular-nums sm:w-28"
                      aria-label="Core GC target percentage"
                    />
                  </Field>
                </div>
              </CardContent>
            </Card>

            {/* ------------------------------------------ inbound */}
            <Card id="inbound" className="gap-0 py-0 scroll-mt-4 shadow-none">
              <CardContent className="flex flex-col gap-5 p-5">
                <div>
                  <h2 className="font-heading text-base font-semibold">
                    Inbound &amp; listener
                  </h2>
                  <p className="mt-0.5 text-[13px] text-muted-foreground">
                    The local ports other applications connect to. Every setup
                    has its own ports, so they are edited on the Setups page.
                  </p>
                </div>

                <div className="flex flex-col divide-y divide-hairline">
                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3"
                  >
                    <FieldContent>
                      <FieldTitle>Listen on the host (LAN)</FieldTitle>
                      <FieldDescription>
                        Off by default, so only this machine can reach the proxy
                        ports. Turn it on to share them with the network.
                      </FieldDescription>
                    </FieldContent>
                    <Switch
                      checked={draft.allowLan}
                      onCheckedChange={(val) => update("allowLan", val)}
                      aria-label="Listen on the host"
                    />
                  </Field>

                  {draft.allowLan && (
                    <Field className="py-3">
                      <FieldLabel htmlFor="proxy-listen-host">
                        Listen host address
                      </FieldLabel>
                      <Input
                        id="proxy-listen-host"
                        type="text"
                        value={draft.proxyListenHost}
                        onChange={(e) =>
                          update("proxyListenHost", e.target.value)
                        }
                        placeholder="0.0.0.0"
                        className="font-mono text-xs"
                      />
                    </Field>
                  )}

                  <KillSwitchSettingRow />
                </div>

                <div className="flex flex-col gap-4 border-t border-hairline pt-5">
                  <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                    <Field>
                      <FieldLabel htmlFor="tun-stack">TUN stack</FieldLabel>
                      <SelectField
                        value={draft.tunStack}
                        onValueChange={(val) => update("tunStack", val)}
                        options={[
                          { value: "system", label: "System" },
                          { value: "gvisor", label: "gVisor" },
                          { value: "mixed", label: "Mixed" },
                        ]}
                        id="tun-stack"
                        className="w-full"
                      />
                    </Field>
                    <Field>
                      <FieldLabel htmlFor="tun-mtu">TUN MTU</FieldLabel>
                      <Input
                        id="tun-mtu"
                        type="number"
                        value={draft.tunMtu}
                        onChange={(e) => update("tunMtu", Number(e.target.value))}
                        className="tabular-nums"
                      />
                    </Field>
                  </div>

                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6"
                  >
                    <FieldContent>
                      <FieldTitle>Strict route</FieldTitle>
                      <FieldDescription>
                        Prevent traffic from leaking outside the TUN interface.
                      </FieldDescription>
                    </FieldContent>
                    <Switch
                      checked={draft.strictRoute}
                      onCheckedChange={(val) => update("strictRoute", val)}
                      aria-label="Strict route"
                    />
                  </Field>
                </div>
              </CardContent>
            </Card>

            {/* --------------------------------------- connection */}
            <Card id="connection" className="gap-0 py-0 scroll-mt-4 shadow-none">
              <CardContent className="flex flex-col gap-5 p-5">
                <div>
                  <h2 className="font-heading text-base font-semibold">
                    Connection &amp; routing
                  </h2>
                  <p className="mt-0.5 text-[13px] text-muted-foreground">
                    How Lumina measures servers and picks the one that carries
                    your traffic.
                  </p>
                </div>

                <Field>
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <FieldLabel htmlFor="connection-test-url">
                      Connection test address
                    </FieldLabel>
                    <div className="flex flex-wrap gap-2">
                      {[
                        {
                          label: "gstatic",
                          url: "http://www.gstatic.com/generate_204",
                        },
                        {
                          label: "cloudflare",
                          url: "https://cp.cloudflare.com/generate_204",
                        },
                        {
                          label: "firefox",
                          url: "http://detectportal.firefox.com/success.txt",
                        },
                      ].map((preset) => (
                        <button
                          key={preset.label}
                          type="button"
                          onClick={() => update("connectionTestUrl", preset.url)}
                          className="min-h-6 rounded-md border border-hairline px-2.5 py-1 text-[11px] text-muted-foreground transition-colors hover:border-hairline-strong hover:text-foreground"
                        >
                          {preset.label}
                        </button>
                      ))}
                    </div>
                  </div>
                  <Input
                    id="connection-test-url"
                    type="url"
                    value={draft.connectionTestUrl}
                    onChange={(e) => update("connectionTestUrl", e.target.value)}
                    placeholder="http://www.gstatic.com/generate_204"
                    className="font-mono text-xs"
                  />
                </Field>

                <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
                  <Field>
                    <FieldLabel htmlFor="latency-timeout">
                      Ping timeout (ms)
                    </FieldLabel>
                    <Input
                      id="latency-timeout"
                      type="number"
                      value={draft.latencyTestTimeoutMs}
                      onChange={(e) =>
                        update("latencyTestTimeoutMs", Number(e.target.value))
                      }
                      className="tabular-nums"
                    />
                  </Field>
                  <Field>
                    <FieldLabel htmlFor="latency-concurrency">
                      Concurrent ping tests
                    </FieldLabel>
                    <Input
                      id="latency-concurrency"
                      type="number"
                      min={1}
                      max={64}
                      value={draft.latencyTestConcurrency}
                      onChange={(e) =>
                        update("latencyTestConcurrency", Number(e.target.value))
                      }
                      className="tabular-nums"
                    />
                  </Field>
                  <Field>
                    <FieldLabel htmlFor="latency-retries">Ping retries</FieldLabel>
                    <Input
                      id="latency-retries"
                      type="number"
                      min={1}
                      max={5}
                      value={draft.latencyTestRetries}
                      onChange={(e) =>
                        update("latencyTestRetries", Number(e.target.value))
                      }
                      className="tabular-nums"
                    />
                  </Field>
                </div>

                <div className="flex flex-col divide-y divide-hairline">
                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3"
                  >
                    <FieldContent>
                      <FieldTitle>Prefer TCP ping</FieldTitle>
                      <FieldDescription>
                        Measure the raw TCP handshake even when the tunnel is
                        open, instead of the HTTP delay.
                      </FieldDescription>
                    </FieldContent>
                    <Switch
                      checked={draft.preferTcpPing}
                      onCheckedChange={(val) => update("preferTcpPing", val)}
                      aria-label="Prefer TCP ping"
                    />
                  </Field>

                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3"
                  >
                    <FieldContent>
                      <FieldTitle>Auto-select the fastest server</FieldTitle>
                      <FieldDescription>
                        Let Lumina pick the lowest-latency server in the auto
                        group.
                      </FieldDescription>
                    </FieldContent>
                    <Switch
                      checked={draft.autoSelect}
                      onCheckedChange={(val) => update("autoSelect", val)}
                      aria-label="Auto-select the fastest server"
                    />
                  </Field>

                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3"
                  >
                    <FieldContent>
                      <FieldTitle>Bypass LAN and private addresses</FieldTitle>
                      <FieldDescription>
                        Send local network traffic straight out, without the
                        proxy.
                      </FieldDescription>
                    </FieldContent>
                    <Switch
                      checked={draft.bypassLan}
                      onCheckedChange={(val) => update("bypassLan", val)}
                      aria-label="Bypass LAN and private addresses"
                    />
                  </Field>

                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3"
                  >
                    <FieldContent>
                      <FieldTitle>Resolve the destination</FieldTitle>
                      <FieldDescription>
                        Turn domain names into addresses before the routing rules
                        are matched.
                      </FieldDescription>
                    </FieldContent>
                    <Switch
                      checked={draft.resolveDestination}
                      onCheckedChange={(val) =>
                        update("resolveDestination", val)
                      }
                      aria-label="Resolve the destination"
                    />
                  </Field>
                </div>

                <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                  <Field>
                    <FieldLabel htmlFor="urltest-interval">
                      URL-test interval (s)
                    </FieldLabel>
                    <Input
                      id="urltest-interval"
                      type="number"
                      value={draft.urlTestIntervalSecs}
                      onChange={(e) =>
                        update("urlTestIntervalSecs", Number(e.target.value))
                      }
                      className="tabular-nums"
                    />
                  </Field>
                  <Field>
                    <FieldLabel htmlFor="urltest-tolerance">
                      URL-test tolerance (ms)
                    </FieldLabel>
                    <Input
                      id="urltest-tolerance"
                      type="number"
                      value={draft.urlTestToleranceMs}
                      onChange={(e) =>
                        update("urlTestToleranceMs", Number(e.target.value))
                      }
                      className="tabular-nums"
                    />
                  </Field>
                  <Field>
                    <FieldLabel htmlFor="max-active-servers">
                      Max active servers (0 = all)
                    </FieldLabel>
                    <Input
                      id="max-active-servers"
                      type="number"
                      min={0}
                      value={draft.maxActiveServers}
                      onChange={(e) =>
                        update("maxActiveServers", Number(e.target.value))
                      }
                      className="tabular-nums"
                    />
                  </Field>
                  <Field>
                    <FieldLabel htmlFor="preferred-country">
                      Preferred country code (optional)
                    </FieldLabel>
                    <Input
                      id="preferred-country"
                      type="text"
                      value={draft.preferredCountry ?? ""}
                      onChange={(e) =>
                        update(
                          "preferredCountry",
                          e.target.value.trim().toUpperCase() || null,
                        )
                      }
                      placeholder="DE, NL, US"
                      className="font-mono text-xs"
                    />
                  </Field>
                </div>

                <Field>
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <FieldLabel htmlFor="sub-user-agent">
                      Subscription User-Agent
                    </FieldLabel>
                    <div className="flex flex-wrap gap-2">
                      {[
                        { label: "Lumina", ua: "Lumina/0.1.0" },
                        { label: "Hiddify", ua: "HiddifyNext/2.0.5" },
                        { label: "v2rayNG", ua: "v2rayNG/1.8.5" },
                      ].map((preset) => (
                        <button
                          key={preset.label}
                          type="button"
                          onClick={() =>
                            update("subscriptionUserAgent", preset.ua)
                          }
                          className="min-h-6 rounded-md border border-hairline px-2.5 py-1 text-[11px] text-muted-foreground transition-colors hover:border-hairline-strong hover:text-foreground"
                        >
                          {preset.label}
                        </button>
                      ))}
                    </div>
                  </div>
                  <Input
                    id="sub-user-agent"
                    type="text"
                    value={draft.subscriptionUserAgent}
                    onChange={(e) =>
                      update("subscriptionUserAgent", e.target.value)
                    }
                    placeholder="Lumina/0.1.0"
                    className="font-mono text-xs"
                  />
                </Field>

                <div className="flex flex-col gap-4 border-t border-hairline pt-5">
                  <div>
                    <h3 className="text-[13px] font-semibold">Speed test defaults</h3>
                    <p className="mt-0.5 text-[12px] text-muted-foreground">
                      How a new speed test starts.
                    </p>
                  </div>

                  <div className="grid grid-cols-1 gap-4 sm:grid-cols-4">
                    <Field>
                      <FieldLabel htmlFor="speed-direction">Direction</FieldLabel>
                      <SelectField
                        value={draft.speedTestDirection}
                        onValueChange={(val) => update("speedTestDirection", val)}
                        options={[
                          { value: "download", label: "Download" },
                          { value: "upload", label: "Upload" },
                          { value: "both", label: "Both" },
                        ]}
                        id="speed-direction"
                        className="w-full"
                      />
                    </Field>
                    <Field>
                      <FieldLabel htmlFor="speed-size-mb">Payload (MB)</FieldLabel>
                      <Input
                        id="speed-size-mb"
                        type="number"
                        min={1}
                        max={50}
                        value={draft.speedTestSizeMb}
                        onChange={(e) =>
                          update("speedTestSizeMb", Number(e.target.value))
                        }
                        className="tabular-nums"
                      />
                    </Field>
                    <Field>
                      <FieldLabel htmlFor="speed-limit">
                        Max servers (0 = all)
                      </FieldLabel>
                      <Input
                        id="speed-limit"
                        type="number"
                        min={0}
                        value={draft.speedTestLimit}
                        onChange={(e) =>
                          update("speedTestLimit", Number(e.target.value))
                        }
                        className="tabular-nums"
                      />
                    </Field>
                    <Field>
                      <FieldLabel htmlFor="speed-timeout">Timeout (s)</FieldLabel>
                      <Input
                        id="speed-timeout"
                        type="number"
                        min={5}
                        max={300}
                        value={draft.speedTestTimeoutSecs}
                        onChange={(e) =>
                          update("speedTestTimeoutSecs", Number(e.target.value))
                        }
                        className="tabular-nums"
                      />
                    </Field>
                  </div>

                  <Field>
                    <FieldLabel htmlFor="speed-download-url">
                      Download test address ({"{bytes}"} placeholder)
                    </FieldLabel>
                    <Input
                      id="speed-download-url"
                      type="url"
                      value={draft.speedTestDownloadUrl}
                      onChange={(e) =>
                        update("speedTestDownloadUrl", e.target.value)
                      }
                      placeholder="https://speed.cloudflare.com/__down?bytes={bytes}"
                      className="font-mono text-xs"
                    />
                  </Field>
                  <Field>
                    <FieldLabel htmlFor="speed-upload-url">
                      Upload test address
                    </FieldLabel>
                    <Input
                      id="speed-upload-url"
                      type="url"
                      value={draft.speedTestUploadUrl}
                      onChange={(e) =>
                        update("speedTestUploadUrl", e.target.value)
                      }
                      placeholder="https://speed.cloudflare.com/__up"
                      className="font-mono text-xs"
                    />
                  </Field>
                </div>

                <Field
                  orientation="horizontal"
                  className="items-center justify-between gap-6 border-t border-hairline pt-5 max-sm:flex-col max-sm:items-stretch max-sm:gap-2"
                >
                  <FieldContent>
                    <FieldTitle>IPv6 mode</FieldTitle>
                    <FieldDescription>
                      How DNS and the TUN interface handle IPv6 addresses.
                    </FieldDescription>
                  </FieldContent>
                  <SelectField
                    value={draft.ipv6Mode}
                    onValueChange={(val) => update("ipv6Mode", val)}
                    options={[
                      { value: "disable", label: "Disable (IPv4 only)" },
                      { value: "preferIpv4", label: "Prefer IPv4" },
                      { value: "preferIpv6", label: "Prefer IPv6" },
                      { value: "ipv6Only", label: "IPv6 only" },
                    ]}
                    className="w-full sm:w-48"
                    ariaLabel="IPv6 mode"
                  />
                </Field>
              </CardContent>
            </Card>

            {/* --------------------------------------------- dns */}
            <Card id="dns" className="gap-0 py-0 scroll-mt-4 shadow-none">
              <CardContent className="flex flex-col gap-5 p-5">
                <div>
                  <h2 className="font-heading text-base font-semibold">
                    DNS &amp; TLS tricks
                  </h2>
                  <p className="mt-0.5 text-[13px] text-muted-foreground">
                    Name resolution and the small tricks that keep a
                    connection alive.
                  </p>
                </div>

                <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                  <Field>
                    <FieldLabel htmlFor="remote-dns">Remote DNS</FieldLabel>
                    <Input
                      id="remote-dns"
                      type="text"
                      value={draft.remoteDns}
                      onChange={(e) => update("remoteDns", e.target.value)}
                    />
                  </Field>
                  <Field>
                    <FieldLabel htmlFor="direct-dns">Direct DNS</FieldLabel>
                    <Input
                      id="direct-dns"
                      type="text"
                      value={draft.directDns}
                      onChange={(e) => update("directDns", e.target.value)}
                    />
                  </Field>
                  <Field>
                    <FieldLabel htmlFor="remote-dns-strategy">
                      Remote DNS strategy
                    </FieldLabel>
                    <SelectField
                      value={draft.remoteDnsDomainStrategy}
                      onValueChange={(val) =>
                        update("remoteDnsDomainStrategy", val)
                      }
                      options={[
                        { value: "disable", label: "IPv4 only" },
                        { value: "preferIpv4", label: "Prefer IPv4" },
                        { value: "preferIpv6", label: "Prefer IPv6" },
                        { value: "ipv6Only", label: "IPv6 only" },
                      ]}
                      id="remote-dns-strategy"
                      className="w-full"
                    />
                  </Field>
                  <Field>
                    <FieldLabel htmlFor="direct-dns-strategy">
                      Direct DNS strategy
                    </FieldLabel>
                    <SelectField
                      value={draft.directDnsDomainStrategy}
                      onValueChange={(val) =>
                        update("directDnsDomainStrategy", val)
                      }
                      options={[
                        { value: "disable", label: "IPv4 only" },
                        { value: "preferIpv4", label: "Prefer IPv4" },
                        { value: "preferIpv6", label: "Prefer IPv6" },
                        { value: "ipv6Only", label: "IPv6 only" },
                      ]}
                      id="direct-dns-strategy"
                      className="w-full"
                    />
                  </Field>
                </div>

                <div className="flex flex-col divide-y divide-hairline">
                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3"
                  >
                    <FieldContent>
                      <FieldTitle>Independent DNS cache</FieldTitle>
                      <FieldDescription>
                        Keep a separate cache for every DNS server.
                      </FieldDescription>
                    </FieldContent>
                    <Switch
                      checked={draft.independentDnsCache}
                      onCheckedChange={(val) => update("independentDnsCache", val)}
                      aria-label="Independent DNS cache"
                    />
                  </Field>
                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3"
                  >
                    <FieldContent>
                      <FieldTitle>Allow insecure certificates</FieldTitle>
                      <FieldDescription>
                        Skip certificate verification on proxy servers.
                      </FieldDescription>
                    </FieldContent>
                    <Switch
                      checked={draft.allowInsecure}
                      onCheckedChange={(val) => update("allowInsecure", val)}
                      aria-label="Allow insecure certificates"
                    />
                  </Field>
                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3"
                  >
                    <FieldContent>
                      <FieldTitle>TLS fragmentation</FieldTitle>
                      <FieldDescription>
                        Split the ClientHello to get past SNI inspection.
                      </FieldDescription>
                    </FieldContent>
                    <Switch
                      checked={draft.tlsFragment}
                      onCheckedChange={(val) => update("tlsFragment", val)}
                      aria-label="TLS fragmentation"
                    />
                  </Field>
                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3"
                  >
                    <FieldContent>
                      <FieldTitle>Multiplexing (Mux)</FieldTitle>
                      <FieldDescription>
                        Carry several streams over one proxy connection.
                      </FieldDescription>
                    </FieldContent>
                    <Switch
                      checked={draft.enableMux}
                      onCheckedChange={(val) => update("enableMux", val)}
                      aria-label="Multiplexing"
                    />
                  </Field>
                </div>

                {draft.tlsFragment && (
                  <div className="grid grid-cols-1 gap-4 border-l-2 border-hairline pl-4 sm:grid-cols-3">
                    <Field>
                      <FieldLabel htmlFor="tls-frag-packets">Packets</FieldLabel>
                      <SelectField
                        value={draft.tlsFragmentPackets}
                        onValueChange={(val) => update("tlsFragmentPackets", val)}
                        options={(
                          ["tlshello", "1-1", "1-2", "1-3", "1-5"] as string[]
                        ).map((option) => ({ value: option, label: option }))}
                        id="tls-frag-packets"
                        className="w-full"
                      />
                    </Field>
                    <Field>
                      <FieldLabel htmlFor="tls-frag-len">Fragment size</FieldLabel>
                      <Input
                        id="tls-frag-len"
                        type="text"
                        value={draft.tlsFragmentLength}
                        onChange={(e) => update("tlsFragmentLength", e.target.value)}
                        placeholder="10-30"
                        className="font-mono text-xs"
                      />
                    </Field>
                    <Field>
                      <FieldLabel htmlFor="tls-frag-interval">Fragment sleep</FieldLabel>
                      <Input
                        id="tls-frag-interval"
                        type="text"
                        value={draft.tlsFragmentInterval}
                        onChange={(e) =>
                          update("tlsFragmentInterval", e.target.value)
                        }
                        placeholder="10-20ms"
                        className="font-mono text-xs"
                      />
                    </Field>
                  </div>
                )}

                {draft.enableMux && (
                  <div className="flex flex-col gap-4 border-l-2 border-hairline pl-4">
                    <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                      <Field>
                        <FieldLabel htmlFor="mux-protocol">Mux protocol</FieldLabel>
                        <SelectField
                          value={draft.muxProtocol}
                          onValueChange={(val) => update("muxProtocol", val)}
                          options={(
                            ["h2mux", "smux", "yamux"] as MuxProtocol[]
                          ).map((option) => ({ value: option, label: option }))}
                          id="mux-protocol"
                          className="w-full"
                        />
                      </Field>
                      <Field>
                        <FieldLabel htmlFor="mux-max-conn">
                          Max connections / concurrency
                        </FieldLabel>
                        <Input
                          id="mux-max-conn"
                          type="number"
                          value={draft.muxMaxConnections}
                          onChange={(e) =>
                            update("muxMaxConnections", Number(e.target.value))
                          }
                          className="tabular-nums"
                        />
                      </Field>
                    </div>
                    <Field
                      orientation="horizontal"
                      className="items-center justify-between gap-6"
                    >
                      <FieldContent>
                        <FieldTitle>Mux padding</FieldTitle>
                        <FieldDescription>
                          Add random padding to multiplexed frames (sing-box).
                        </FieldDescription>
                      </FieldContent>
                      <Switch
                        checked={draft.muxPadding}
                        onCheckedChange={(val) => update("muxPadding", val)}
                        aria-label="Mux padding"
                      />
                    </Field>
                  </div>
                )}
              </CardContent>
            </Card>

            {/* ---------------------------------------------- core */}
            <Card id="core" className="gap-0 py-0 scroll-mt-4 shadow-none">
              <CardContent className="flex flex-col gap-5 p-5">
                <div>
                  <h2 className="font-heading text-base font-semibold">
                    Core engine
                  </h2>
                  <p className="mt-0.5 text-[13px] text-muted-foreground">
                    The proxy binary that carries your traffic.
                  </p>
                </div>

                <div className="flex flex-col gap-2">
                  <FieldLabel>Active proxy core</FieldLabel>
                  <div className="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-4">
                    {(
                      [
                        {
                          id: "singBox" as CoreType,
                          label: "sing-box",
                          desc: "All protocols and the Clash API",
                        },
                        {
                          id: "xray" as CoreType,
                          label: "Xray-core",
                          desc: "XTLS, Reality and XHTTP",
                        },
                        {
                          id: "pattCore" as CoreType,
                          label: "PattCore",
                          desc: "The patterniha Xray fork",
                        },
                        {
                          id: "leaf" as CoreType,
                          label: "Leaf",
                          desc: "Lightweight Rust proxy core",
                        },
                        {
                          id: "mihomo" as CoreType,
                          label: "Mihomo",
                          desc: "Clash Meta core & API",
                        },
                        {
                          id: "concord" as CoreType,
                          label: "Concord",
                          desc: "Fast Rust Clash core",
                        },
                      ] as const
                    ).map((c) => {
                      const active = draft.coreType === c.id;
                      return (
                        <button
                          key={c.id}
                          type="button"
                          aria-pressed={active}
                          onClick={() => update("coreType", c.id)}
                          className={`rounded-lg border p-3 text-left transition-colors ${
                            active
                              ? "border-primary bg-primary/5"
                              : "border-hairline hover:border-hairline-strong"
                          }`}
                        >
                          <div className="text-[13px] font-medium">{c.label}</div>
                          <div className="mt-0.5 text-[11px] text-muted-foreground">
                            {c.desc}
                          </div>
                        </button>
                      );
                    })}
                  </div>
                </div>

                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
                  {(
                    [
                      {
                        id: "singBox" as CoreType,
                        label: "sing-box",
                        info: coreInfo.singbox,
                      },
                      {
                        id: "xray" as CoreType,
                        label: "xray",
                        info: coreInfo.xray,
                      },
                      {
                        id: "pattCore" as CoreType,
                        label: "pattcore",
                        info: coreInfo.pattcore,
                      },
                      {
                        id: "leaf" as CoreType,
                        label: "leaf",
                        info: coreInfo.leaf,
                      },
                      {
                        id: "mihomo" as CoreType,
                        label: "mihomo",
                        info: coreInfo.mihomo,
                      },
                      {
                        id: "concord" as CoreType,
                        label: "concord",
                        info: coreInfo.concord,
                      },
                    ] as const
                  ).map((item) => (
                    <div
                      key={item.id}
                      className="flex flex-col gap-2 rounded-lg border border-hairline bg-field p-3 text-[12px]"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className="font-medium">{item.label}</span>
                        <span
                          className={
                            item.info?.installed
                              ? "font-medium text-success"
                              : "font-medium text-warning"
                          }
                        >
                          {item.info?.installed
                            ? (item.info.version ?? "installed")
                            : "not installed"}
                        </span>
                      </div>
                      {item.info?.path && (
                        <div className="truncate font-mono text-[10px] text-muted-foreground">
                          {item.info.path}
                        </div>
                      )}
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        onClick={() => handleDownloadCore(item.id)}
                        disabled={downloadingCore !== null}
                        className="w-full"
                      >
                        {downloadingCore === item.id ? (
                          <Loader2 className="animate-spin" data-icon="inline-start" />
                        ) : (
                          <Download data-icon="inline-start" />
                        )}
                        {item.info?.installed
                          ? `Update ${item.label}`
                          : `Download ${item.label}`}
                      </Button>
                      {item.id === "xray" && (
                        <Button
                          type="button"
                          variant="outline"
                          size="sm"
                          onClick={() => handleDownloadCore("xray", "v26.6.27")}
                          disabled={downloadingCore !== null}
                          title="Xray 26.7+ blocks VLESS without TLS. Install v26.6.27 to allow plaintext VLESS."
                          className="w-full text-[11px]"
                        >
                          <Download data-icon="inline-start" />
                          Install v26.6.27 (no-TLS VLESS)
                        </Button>
                      )}
                    </div>
                  ))}
                </div>

                <CoreUpdateRow coreType={draft.coreType} coreLabel={coreLabel} />

                <Field>
                  <FieldLabel htmlFor="custom-core-path">
                    Custom {coreLabel} binary path (optional)
                  </FieldLabel>
                  <Input
                    id="custom-core-path"
                    type="text"
                    value={
                      draft.coreType === "xray"
                        ? (draft.customXrayPath ?? "")
                        : draft.coreType === "pattCore"
                          ? (draft.customPattcorePath ?? "")
                          : draft.coreType === "leaf"
                            ? (draft.customLeafPath ?? "")
                            : draft.coreType === "mihomo"
                              ? (draft.customMihomoPath ?? "")
                              : draft.coreType === "concord"
                                ? (draft.customConcordPath ?? "")
                                : (draft.customCorePath ?? "")
                    }
                    onChange={(e) =>
                      update(
                        draft.coreType === "xray"
                          ? "customXrayPath"
                          : draft.coreType === "pattCore"
                            ? "customPattcorePath"
                            : draft.coreType === "leaf"
                              ? "customLeafPath"
                              : draft.coreType === "mihomo"
                                ? "customMihomoPath"
                                : draft.coreType === "concord"
                                  ? "customConcordPath"
                                  : "customCorePath",
                        e.target.value || null,
                      )
                    }
                    placeholder={
                      draft.coreType === "xray"
                        ? "/usr/bin/xray"
                        : draft.coreType === "pattCore"
                          ? "/usr/bin/pattcore"
                          : draft.coreType === "leaf"
                            ? "/usr/bin/leaf"
                            : draft.coreType === "mihomo"
                              ? "/usr/bin/mihomo"
                              : draft.coreType === "concord"
                                ? "/usr/bin/concord"
                                : "/usr/bin/sing-box"
                    }
                    className="font-mono text-xs"
                  />
                </Field>

                <Field
                  orientation="horizontal"
                  className="items-center justify-between gap-6 border-t border-hairline pt-5 max-sm:flex-col max-sm:items-stretch max-sm:gap-2"
                >
                  <FieldContent>
                    <FieldTitle>Core log level</FieldTitle>
                    <FieldDescription>
                      How verbose the {coreLabel} logs are.
                    </FieldDescription>
                  </FieldContent>
                  <SelectField
                    value={draft.coreLogLevel}
                    onValueChange={(val) => update("coreLogLevel", val)}
                    options={(
                      ["trace", "debug", "info", "warn", "error"] as CoreLogLevel[]
                    ).map((option) => ({ value: option, label: option }))}
                    className="w-full sm:w-44"
                    ariaLabel="Core log level"
                  />
                </Field>

                <div className="flex flex-wrap gap-2">
                  <Button type="button" variant="outline" onClick={handleExportConfig}>
                    {copiedConfig ? (
                      <Check className="text-success" data-icon="inline-start" />
                    ) : (
                      <FileJson data-icon="inline-start" />
                    )}
                    Copy JSON
                    <Copy className="text-muted-foreground" data-icon="inline-end" />
                  </Button>
                  <Button type="button" variant="outline" onClick={handlePreviewConfig}>
                    <Eye data-icon="inline-start" />
                    Preview JSON
                  </Button>
                </div>
              </CardContent>
            </Card>

            {/* ------------------------------------------- service */}
            <Card id="service" className="gap-0 py-0 scroll-mt-4 shadow-none">
              <CardContent className="flex flex-col gap-5 p-5">
                <div className="flex items-start justify-between gap-3">
                  <div>
                    <h2 className="font-heading text-base font-semibold">
                      Service &amp; boot
                    </h2>
                    <p className="mt-0.5 text-[13px] text-muted-foreground">
                      The luminad background service and how it starts.
                    </p>
                  </div>
                  {serviceStatus && (
                    <span
                      className={`shrink-0 rounded-full border px-2.5 py-0.5 text-[11px] font-medium ${
                        serviceStatus.active
                          ? "border-success/30 bg-success-soft text-success"
                          : "border-hairline text-muted-foreground"
                      }`}
                    >
                      {serviceStatus.active ? "Running" : "Stopped"}
                    </span>
                  )}
                </div>

                <div className="flex flex-col divide-y divide-hairline">
                  <Field
                    orientation="horizontal"
                    className="items-center justify-between gap-6 py-3"
                  >
                    <FieldContent>
                      <FieldTitle>Start the service on boot</FieldTitle>
                      <FieldDescription>
                        Runs luminad.service in the background at login, without
                        launching the interface.
                      </FieldDescription>
                    </FieldContent>
                    <Switch
                      checked={serviceStatus?.enabled ?? false}
                      onCheckedChange={toggleStartOnBoot}
                      aria-label="Start the service on boot"
                    />
                  </Field>

                  {localService.isAvailable() && (
                    <Field
                      orientation="horizontal"
                      className="items-center justify-between gap-6 py-3"
                    >
                      <FieldContent>
                        <FieldTitle>Start the app on boot</FieldTitle>
                        <FieldDescription>
                          Launches Lumina in the tray when you log in.
                        </FieldDescription>
                      </FieldContent>
                      <Switch
                        checked={appAutostart?.enabled ?? false}
                        onCheckedChange={toggleAppAutostart}
                        aria-label="Start the app on boot"
                      />
                    </Field>
                  )}
                </div>

                {localService.isAvailable() && (
                  <div className="flex flex-wrap gap-2">
                    <Button type="button" variant="outline" onClick={startLocalService}>
                      <Play data-icon="inline-start" />
                      Start service
                    </Button>
                    <Button type="button" variant="outline" onClick={restartLocalService}>
                      <RotateCw data-icon="inline-start" />
                      Restart
                    </Button>
                    <Button
                      type="button"
                      variant="outline"
                      onClick={stopLocalService}
                      className="text-danger hover:text-danger"
                    >
                      <Square data-icon="inline-start" />
                      Stop
                    </Button>
                  </div>
                )}

                <Field>
                  <FieldLabel htmlFor="service-url">Service endpoint address</FieldLabel>
                  <div className="flex flex-col gap-2 sm:flex-row">
                    <Input
                      id="service-url"
                      type="url"
                      value={serverInput}
                      onChange={(e) => setServerInput(e.target.value)}
                      placeholder="http://127.0.0.1:17420"
                      className="font-mono text-xs"
                    />
                    <Button
                      type="button"
                      variant="outline"
                      onClick={() =>
                        void updateServerUrl(serverInput).catch((err) =>
                          showToast(String(err), "error")
                        )
                      }
                    >
                      Reconnect
                    </Button>
                  </div>
                </Field>
              </CardContent>
            </Card>

            {/* ------------------------------------------ security */}
            <Card id="security" className="gap-0 py-0 scroll-mt-4 shadow-none">
              <CardContent className="flex flex-col gap-5 p-5">
                <div className="flex items-start justify-between gap-3">
                  <div>
                    <h2 className="font-heading text-base font-semibold">
                      Security &amp; login
                    </h2>
                    <p className="mt-0.5 text-[13px] text-muted-foreground">
                      Protect remote or server deployments with a password.
                    </p>
                  </div>
                  {authStatus?.enabled && (
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      onClick={() =>
                        void logout().catch((err) => showToast(String(err), "error"))
                      }
                    >
                      <LogOut data-icon="inline-start" />
                      Sign out
                    </Button>
                  )}
                </div>

                {!authStatus?.enabled ? (
                  <div className="flex flex-col gap-4">
                    <p className="text-[13px] leading-relaxed text-muted-foreground">
                      Lumina protects its API with a password, stored with
                      PBKDF2-SHA256 and a brute-force lockout.
                    </p>
                    <FieldGroup className="gap-3">
                      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                        <Field>
                          <FieldLabel htmlFor="auth-username">Username</FieldLabel>
                          <Input
                            id="auth-username"
                            type="text"
                            value={authUsername}
                            onChange={(e) => setAuthUsername(e.target.value)}
                            placeholder="admin"
                          />
                        </Field>
                        <Field>
                          <FieldLabel htmlFor="auth-new-password">
                            New password
                          </FieldLabel>
                          <Input
                            id="auth-new-password"
                            type="password"
                            value={newPassword}
                            onChange={(e) => setNewPassword(e.target.value)}
                            placeholder="At least 6 characters"
                          />
                        </Field>
                        <Field>
                          <FieldLabel htmlFor="auth-confirm-password">
                            Confirm password
                          </FieldLabel>
                          <Input
                            id="auth-confirm-password"
                            type="password"
                            value={confirmPassword}
                            onChange={(e) => setConfirmPassword(e.target.value)}
                            placeholder="Repeat the password"
                          />
                        </Field>
                      </div>
                    </FieldGroup>
                    <Button
                      type="button"
                      disabled={authBusy}
                      onClick={async () => {
                        if (newPassword.length < 6) {
                          showToast("Password must be at least 6 characters", "error");
                          return;
                        }
                        if (newPassword !== confirmPassword) {
                          showToast("Passwords do not match", "error");
                          return;
                        }
                        setAuthBusy(true);
                        try {
                          await setAuthPassword(
                            authUsername.trim() || "admin",
                            newPassword,
                          );
                          setNewPassword("");
                          setConfirmPassword("");
                        } catch (err) {
                          showToast(
                            err instanceof Error ? err.message : String(err),
                            "error",
                          );
                        } finally {
                          setAuthBusy(false);
                        }
                      }}
                      className="self-start"
                    >
                      <KeyRound data-icon="inline-start" />
                      Enable login protection
                    </Button>
                  </div>
                ) : (
                  <div className="flex flex-col gap-5">
                    <p className="text-[13px] text-muted-foreground">
                      Signed in as{" "}
                      <span className="font-mono text-foreground">
                        {authStatus.username ?? "admin"}
                      </span>
                      . Login protection is active.
                    </p>

                    <div className="flex flex-col gap-3 border-t border-hairline pt-5">
                      <h3 className="text-[13px] font-semibold">Change the password</h3>
                      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                        <Field>
                          <FieldLabel htmlFor="change-current-password">
                            Current password
                          </FieldLabel>
                          <Input
                            id="change-current-password"
                            type="password"
                            value={currentPassword}
                            onChange={(e) => setCurrentPassword(e.target.value)}
                          />
                        </Field>
                        <Field>
                          <FieldLabel htmlFor="change-new-password">
                            New password
                          </FieldLabel>
                          <Input
                            id="change-new-password"
                            type="password"
                            value={newPassword}
                            onChange={(e) => setNewPassword(e.target.value)}
                          />
                        </Field>
                        <Field>
                          <FieldLabel htmlFor="change-confirm-password">
                            Confirm new password
                          </FieldLabel>
                          <Input
                            id="change-confirm-password"
                            type="password"
                            value={confirmPassword}
                            onChange={(e) => setConfirmPassword(e.target.value)}
                          />
                        </Field>
                      </div>
                      <Button
                        type="button"
                        variant="outline"
                        disabled={authBusy}
                        onClick={async () => {
                          if (newPassword.length < 6) {
                            showToast(
                              "New password must be at least 6 characters",
                              "error",
                            );
                            return;
                          }
                          if (newPassword !== confirmPassword) {
                            showToast("New passwords do not match", "error");
                            return;
                          }
                          setAuthBusy(true);
                          try {
                            await changeAuthPassword(currentPassword, newPassword);
                            setCurrentPassword("");
                            setNewPassword("");
                            setConfirmPassword("");
                          } catch (err) {
                            showToast(
                              err instanceof Error ? err.message : String(err),
                              "error",
                            );
                          } finally {
                            setAuthBusy(false);
                          }
                        }}
                        className="self-start"
                      >
                        <KeyRound data-icon="inline-start" />
                        Update the password
                      </Button>
                    </div>

                    <div className="flex flex-col gap-3 border-t border-hairline pt-5">
                      <h3 className="text-[13px] font-semibold">
                        Disable login protection
                      </h3>
                      <div className="flex flex-col gap-2 sm:flex-row">
                        <Input
                          type="password"
                          value={disablePassword}
                          onChange={(e) => setDisablePassword(e.target.value)}
                          placeholder="Enter the current password to disable it"
                          aria-label="Current password"
                          className="flex-1"
                        />
                        <Button
                          type="button"
                          variant="outline"
                          disabled={authBusy || !disablePassword}
                          onClick={async () => {
                            setAuthBusy(true);
                            try {
                              await disableAuth(disablePassword);
                              setDisablePassword("");
                            } catch (err) {
                              showToast(
                                err instanceof Error ? err.message : String(err),
                                "error",
                              );
                            } finally {
                              setAuthBusy(false);
                            }
                          }}
                        >
                          <Power data-icon="inline-start" />
                          Disable
                        </Button>
                      </div>
                    </div>
                  </div>
                )}
              </CardContent>
            </Card>

            <BackupRestoreCard />
            <WifiAutoSwitchCard />
          </div>
        </div>
      </PageBody>

      <Dialog open={previewJson !== null} onOpenChange={(open) => !open && setPreviewJson(null)}>
        <DialogContent className="max-w-2xl">
          <DialogHeader>
            <DialogTitle>
              {draft.coreType === "xray"
                ? "Xray"
                : draft.coreType === "pattCore"
                  ? "PattCore"
                  : draft.coreType === "leaf"
                    ? "Leaf"
                    : draft.coreType === "mihomo"
                      ? "Mihomo"
                      : draft.coreType === "concord"
                        ? "Concord"
                        : "sing-box"}{" "}
              configuration
            </DialogTitle>
            <DialogDescription>
              The configuration the core is running with right now.
            </DialogDescription>
          </DialogHeader>
          <pre className="max-h-[60vh] overflow-auto rounded-lg border border-hairline bg-field p-4 font-mono text-[11px] leading-relaxed select-text">
            {previewJson}
          </pre>
        </DialogContent>
      </Dialog>
    </div>
  );
}

function KillSwitchSettingRow() {
  const { showToast } = useLumina();
  const [status, setStatus] = useState<KillSwitchStatus | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    void api
      .getKillSwitchStatus()
      .then(setStatus)
      .catch(() => {});
  }, []);

  const handleToggle = async (enabled: boolean) => {
    setBusy(true);
    try {
      const next = await api.setKillSwitch(enabled);
      setStatus(next);
      showToast(
        enabled ? "Kill switch enabled" : "Kill switch disabled",
        "success"
      );
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "error");
    } finally {
      setBusy(false);
    }
  };

  return (
    <Field orientation="horizontal" className="items-center justify-between gap-6 py-3">
      <FieldContent>
        <div className="flex items-center gap-2">
          <FieldTitle>Firewall kill switch</FieldTitle>
          {status ? (
            <Badge variant={status.active ? "default" : "secondary"}>
              {status.active ? "Active" : status.backend}
            </Badge>
          ) : null}
        </div>
        <FieldDescription>
          {status?.detail ??
            "Block non-tunnel outbound traffic if the proxy core stops unexpectedly."}
        </FieldDescription>
      </FieldContent>
      <Switch
        checked={Boolean(status?.enabled)}
        disabled={busy || (status !== null && !status.supported)}
        onCheckedChange={(val) => void handleToggle(val)}
        aria-label="Firewall kill switch"
      />
    </Field>
  );
}

function BackupRestoreCard() {
  const { refreshBootstrap, showToast } = useLumina();
  const [passphrase, setPassphrase] = useState("");
  const [busy, setBusy] = useState(false);
  const fileRef = useRef<HTMLInputElement | null>(null);

  const handleExport = async () => {
    setBusy(true);
    try {
      const bundle = await api.exportBackup();
      const text = await encryptBackupBundle(bundle, passphrase);
      const blob = new Blob([text], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `lumina-backup-${new Date().toISOString().slice(0, 10)}.lumina`;
      a.click();
      URL.revokeObjectURL(url);
      showToast(
        passphrase.trim() ? "Exported encrypted .lumina backup" : "Exported .lumina backup",
        "success"
      );
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "error");
    } finally {
      setBusy(false);
    }
  };

  const handleImport = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    setBusy(true);
    try {
      const raw = await file.text();
      const bundle = await decryptBackupBundle(raw, passphrase);
      await api.importBackup(bundle);
      await refreshBootstrap();
      showToast("Restored backup bundle", "success");
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "error");
    } finally {
      setBusy(false);
    }
  };

  return (
    <Card className="gap-0 py-0">
      <CardContent className="flex flex-col gap-4 p-6">
        <div>
          <h2 className="font-heading text-sm font-medium">
            Backup &amp; restore (.lumina)
          </h2>
          <p className="mt-1 text-[13px] text-muted-foreground">
            Export or restore all profiles, setups, groups, routing rules, and canvas topology.
            Provide a passphrase to encrypt with AES-256-GCM.
          </p>
        </div>

        <Field>
          <FieldLabel htmlFor="backup-passphrase">
            Encryption passphrase (optional)
          </FieldLabel>
          <Input
            id="backup-passphrase"
            type="password"
            value={passphrase}
            onChange={(e) => setPassphrase(e.target.value)}
            placeholder="Leave empty for unencrypted JSON"
          />
          {!passphrase.trim() && (
            <p className="text-[12px] leading-relaxed text-warning">
              Without a passphrase the file holds your subscription addresses,
              proxy passwords, and tokens in plain text. Anyone who has the
              file can use your servers.
            </p>
          )}
        </Field>

        <p className="text-[12px] leading-relaxed text-muted-foreground">
          A restored backup keeps your profiles and rules. The core path, the
          sharing of the proxy with the network, and the check of the server
          certificates are always taken from this machine, never from the file.
        </p>

        <div className="flex flex-wrap gap-2">
          <Button
            type="button"
            variant="outline"
            disabled={busy}
            onClick={() => void handleExport()}
          >
            <Download data-icon="inline-start" />
            Export .lumina
          </Button>
          <Button
            type="button"
            variant="outline"
            disabled={busy}
            onClick={() => fileRef.current?.click()}
          >
            <Upload data-icon="inline-start" />
            Import .lumina
          </Button>
          <input
            ref={fileRef}
            type="file"
            accept=".lumina,.json,application/json"
            className="hidden"
            onChange={(e) => void handleImport(e)}
          />
        </div>
      </CardContent>
    </Card>
  );
}

function WifiAutoSwitchCard() {
  const { settings, saveSettings, setups, showToast } = useLumina();
  const [netInfo, setNetInfo] = useState<NetworkInfo | null>(null);
  const [ssidPattern, setSsidPattern] = useState("");
  const [action, setAction] = useState<"connect" | "disconnect" | "switchSetup">("connect");
  const [setupId, setSetupId] = useState("");

  useEffect(() => {
    void api
      .getCurrentNetwork()
      .then(setNetInfo)
      .catch(() => {});
  }, []);

  const rules = settings.networkRules ?? [];

  const saveRules = async (next: NetworkRule[]) => {
    try {
      await saveSettings({ networkRules: next });
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "error");
    }
  };

  const handleAdd = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!ssidPattern.trim()) return;
    const next: NetworkRule = {
      id: crypto.randomUUID(),
      enabled: true,
      ssidPattern: ssidPattern.trim(),
      action,
      setupId: action === "switchSetup" && setupId ? setupId : null,
    };
    await saveRules([...rules, next]);
    setSsidPattern("");
    showToast("Wi-Fi rule added", "success");
  };

  return (
    <Card className="gap-0 py-0">
      <CardContent className="flex flex-col gap-4 p-6">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="font-heading text-sm font-medium">
              Wi-Fi auto-switch rules
            </h2>
            <p className="mt-1 text-[13px] text-muted-foreground">
              Automatically connect, disconnect, or switch setups when joining a matching Wi-Fi SSID (supports * wildcards).
            </p>
          </div>
          {netInfo ? (
            <Badge variant="secondary" className="gap-1.5 font-mono text-[11px]">
              <Wifi className="size-3" aria-hidden="true" />
              {netInfo.ssid ?? (netInfo.supported ? "Not on Wi-Fi" : netInfo.backend)}
            </Badge>
          ) : null}
        </div>

        <form
          onSubmit={handleAdd}
          className="grid gap-3 md:grid-cols-[minmax(0,1fr)_160px_160px_auto] md:items-end"
        >
          <Field>
            <FieldLabel htmlFor="wifi-ssid-pattern">SSID pattern</FieldLabel>
            <Input
              id="wifi-ssid-pattern"
              value={ssidPattern}
              onChange={(e) => setSsidPattern(e.target.value)}
              placeholder="Cafe-* or HomeWiFi"
            />
          </Field>
          <Field>
            <FieldLabel>Action</FieldLabel>
            <SelectField
              value={action}
              onValueChange={(v) =>
                setAction(v as "connect" | "disconnect" | "switchSetup")
              }
              options={[
                { value: "connect", label: "Connect" },
                { value: "disconnect", label: "Disconnect" },
                { value: "switchSetup", label: "Connect setup" },
              ]}
            />
          </Field>
          <Field>
            <FieldLabel>Setup (if switch)</FieldLabel>
            <SelectField
              value={setupId || setups[0]?.id || ""}
              onValueChange={setSetupId}
              options={
                setups.length > 0
                  ? setups.map((s) => ({ value: s.id, label: s.name }))
                  : [{ value: "", label: "No setups" }]
              }
            />
          </Field>
          <Button type="submit" disabled={!ssidPattern.trim()}>
            <Plus className="size-4" aria-hidden="true" />
            Add rule
          </Button>
        </form>

        {rules.length > 0 && (
          <div className="divide-y divide-hairline overflow-hidden rounded-lg border border-hairline">
            {rules.map((r) => (
              <div
                key={r.id}
                className="flex items-center justify-between gap-3 px-4 py-3"
              >
                <div className="flex min-w-0 flex-1 items-center gap-3">
                  <Switch
                    checked={r.enabled}
                    onCheckedChange={(checked) =>
                      void saveRules(
                        rules.map((item) =>
                          item.id === r.id ? { ...item, enabled: checked } : item
                        )
                      )
                    }
                    aria-label={`Enable Wi-Fi rule for ${r.ssidPattern}`}
                  />
                  <span className="truncate font-mono text-[13px]">
                    {r.ssidPattern}
                  </span>
                </div>
                <div className="flex items-center gap-2">
                  <Badge variant="outline">{r.action}</Badge>
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon-sm"
                    aria-label={`Delete Wi-Fi rule for ${r.ssidPattern}`}
                    onClick={() =>
                      void saveRules(rules.filter((item) => item.id !== r.id))
                    }
                    className="text-muted-foreground hover:text-danger"
                  >
                    <Trash2 aria-hidden="true" />
                  </Button>
                </div>
              </div>
            ))}
          </div>
        )}
      </CardContent>
    </Card>
  );
}

function CoreUpdateRow({
  coreType,
  coreLabel,
}: {
  coreType: CoreType;
  coreLabel: string;
}) {
  const { refreshBootstrap, showToast } = useLumina();
  const [checking, setChecking] = useState(false);
  const [upgrading, setUpgrading] = useState(false);
  const [info, setInfo] = useState<CoreUpdateInfo | null>(null);

  const handleCheck = async () => {
    setChecking(true);
    try {
      const res = await api.checkCoreUpdate(coreType);
      setInfo(res);
      showToast(
        res.updateAvailable
          ? `Update available for ${coreLabel}: ${res.latestVersion}`
          : `${coreLabel} is up to date`,
        res.updateAvailable ? "info" : "success"
      );
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "error");
    } finally {
      setChecking(false);
    }
  };

  const handleUpgrade = async () => {
    setUpgrading(true);
    try {
      const updated = await api.upgradeCore(coreType);
      await refreshBootstrap();
      setInfo((prev) =>
        prev
          ? {
              ...prev,
              installedVersion: updated.version ?? prev.latestVersion,
              updateAvailable: false,
            }
          : prev
      );
      showToast(`Upgraded ${coreLabel} successfully`, "success");
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "error");
    } finally {
      setUpgrading(false);
    }
  };

  return (
    <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-hairline bg-panel px-4 py-3">
      <div className="min-w-0">
        <div className="flex items-center gap-2 text-[13px] font-medium">
          <span>Core updates ({coreLabel})</span>
          {info ? (
            <Badge variant={info.updateAvailable ? "default" : "secondary"}>
              {info.updateAvailable
                ? `Update ${info.latestVersion ?? ""}`
                : "Up to date"}
            </Badge>
          ) : null}
        </div>
        <div className="text-[11px] text-muted-foreground">
          {info
            ? `Installed: ${info.installedVersion ?? "none"} · Latest: ${info.latestVersion ?? "unknown"}`
            : "Check GitHub releases and upgrade with automatic rollback on failure."}
        </div>
      </div>

      <div className="flex flex-wrap gap-2">
        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled={checking || upgrading}
          onClick={() => void handleCheck()}
        >
          <RotateCw
            className={checking ? "size-3.5 animate-spin" : "size-3.5"}
            aria-hidden="true"
          />
          Check updates
        </Button>
        <Button
          type="button"
          variant={info?.updateAvailable ? "default" : "outline"}
          size="sm"
          disabled={checking || upgrading}
          onClick={() => void handleUpgrade()}
        >
          <Download className="size-3.5" aria-hidden="true" />
          {upgrading ? "Upgrading..." : "Upgrade with rollback"}
        </Button>
      </div>
    </div>
  );
}
