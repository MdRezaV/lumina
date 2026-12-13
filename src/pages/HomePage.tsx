import { useEffect, useRef, useState } from "react"
import {
  AlertTriangle,
  Check,
  ChevronRight,
  Copy,
  Download,
  Globe,
  Plug,
  Play,
  Plus,
  Power,
  QrCode,
  RefreshCw,
  ShieldCheck,
  Trash2,
  Waypoints,
} from "lucide-react"
import type { LucideIcon } from "lucide-react"
import { LanShareModal } from "../components/LanShareModal"
import { LeakTestModal } from "../components/LeakTestModal"
import { PageBody, PageHeader } from "../components/PageHeader"
import { SignalBars } from "../components/SignalBars"
import { StatusChip } from "../components/Status"
import { TunnelGauge } from "../components/TunnelGauge"
import { ThroughputChart } from "../components/ThroughputChart"
import { UsageMeter } from "../components/UsageMeter"
import { Button } from "../components/ui/button"
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "../components/ui/card"
import { Input } from "../components/ui/input"
import { Label } from "../components/ui/label"
import { SelectField } from "../components/SelectField"
import { ToggleGroup, ToggleGroupItem } from "../components/ui/toggle-group"
import {
  displayName,
  formatBytes,
  formatDuration,
  formatRemainingDays,
  formatSpeed,
  latencyTone,
  CONNECTION_COPY,
} from "../lib/format";
import { useLuminaStats } from "../store/liveStore";
import { useLumina } from "../store/useLuminaStore";
import type { Profile, ProxyMode } from "../types/lumina";

const PROXY_MODES: {
  id: ProxyMode;
  label: string;
  hint: string;
  icon: LucideIcon;
}[] = [
  {
    id: "systemProxy",
    label: "System proxy",
    hint: "Route the browser and system apps",
    icon: Globe,
  },
  {
    id: "proxyOnly",
    label: "Proxy only",
    hint: "Just the apps that use the local ports",
    icon: Plug,
  },
  {
    id: "tun",
    label: "TUN",
    hint: "Capture every interface, including UDP",
    icon: Waypoints,
  },
];

/** Radix reserves the empty string for a placeholder, so "no group" needs a key. */
const NO_GROUP = "__no_group__";

const GROUP_KIND_LABELS: Record<string, string> = {
  urlTest: "Automatic recovery",
  select: "Picked by hand",
  fallback: "Automatic recovery",
};

function groupKindLabel(kind: string): string {
  return GROUP_KIND_LABELS[kind] ?? "Group";
}

// Whether the text is an address of the machine. An address that is not
// one is no address at all, so the core keeps the loopback.
function isIpAddress(host: string): boolean {
  const h = host.trim();
  if (/^\d{1,3}(\.\d{1,3}){3}$/.test(h)) {
    return h.split(".").every((part) => Number(part) <= 255);
  }
  // An IPv6 address holds only hex digits and colons.
  return h.includes(":") && /^[0-9a-f:]+$/i.test(h);
}

// Whether the address is the loopback, where only this machine can reach it.
function isLoopbackAddress(host: string): boolean {
  const h = host.trim().toLowerCase();
  return (
    h === "127.0.0.1" ||
    h.startsWith("127.") ||
    h === "::1" ||
    h === "0:0:0:0:0:0:0:1"
  );
}

// The address the proxy listens on, the same way the core works it out:
// the address of the setup, but only when the sharing with the network is
// switched on, and only when the address is one.
function listenAddr(allowLan: boolean, host?: string): string {
  if (!allowLan) {
    return "127.0.0.1";
  }
  const h = (host ?? "").trim();
  if (h === "") {
    return "0.0.0.0";
  }
  return isIpAddress(h) ? h : "127.0.0.1";
}

// Whether an address asks for the network: an address of the machine that
// is not the loopback.
function hostWantsLan(host: string): boolean {
  const h = host.trim();
  return isIpAddress(h) && !isLoopbackAddress(h);
}

export function HomePage() {
  const {
    profiles,
    groups,
    activeProfile,
    activeNode,
    activeGroup,
    connection,
    resolvedAutoNode,
    resolvedAutoNodeName,
    settings,
    coreInfo,
    setups,
    defaultSetup,
    toggleConnect,
    setActiveProfile,
    setActiveGroup,
    testNodeLatency,
    testSetupLatency,
    updateProfileSubscription,
    saveSettings,
    updateSetup,
    downloadCore,
    setAddModalOpen,
    setActiveTab,
    connectSetup,
    disconnectSetup,
    deleteSetup,
    showToast,
  } = useLumina();
  const stats = useLuminaStats();

  const [pinging, setPinging] = useState(false);
  const [setupPinging, setSetupPinging] = useState<Record<string, boolean>>({});
  const [setupLatencies, setSetupLatencies] = useState<
    Record<string, { latencyMs: number | null; error?: string | null }>
  >({});
  const [updatingSub, setUpdatingSub] = useState(false);
  const [leakModalOpen, setLeakModalOpen] = useState(false);
  const [lanModalOpen, setLanModalOpen] = useState(false);
  const [copiedPort, setCopiedPort] = useState<string | null>(null);
  const [listenHost, setListenHost] = useState(
    defaultSetup?.listenHost ?? "127.0.0.1"
  );
  const [mixedPort, setMixedPort] = useState(
    String(defaultSetup?.mixedPort ?? settings.mixedPort)
  );
  const [httpPort, setHttpPort] = useState(
    String(defaultSetup?.httpPort ?? settings.httpPort)
  );
  const [savingEndpoint, setSavingEndpoint] = useState(false);
  // The address the proxy really listens on: the address of the setup, but
  // only when the sharing with the network is switched on in the settings.
  // The card has to show the address that works, not the one that was asked
  // for, or the address that is copied leads nowhere.
  const effectiveListenHost = listenAddr(
    settings.allowLan,
    defaultSetup?.listenHost
  );
  // The mark that shows the copied port fades on its own.
  const copiedTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    setListenHost(defaultSetup?.listenHost ?? "127.0.0.1");
    setMixedPort(String(defaultSetup?.mixedPort ?? settings.mixedPort));
    setHttpPort(String(defaultSetup?.httpPort ?? settings.httpPort));
  }, [
    defaultSetup?.id,
    defaultSetup?.listenHost,
    defaultSetup?.mixedPort,
    defaultSetup?.httpPort,
    settings.mixedPort,
    settings.httpPort,
  ]);

  useEffect(
    () => () => {
      if (copiedTimerRef.current !== null) {
        clearTimeout(copiedTimerRef.current);
        copiedTimerRef.current = null;
      }
    },
    []
  );

  const sub = activeProfile?.subscriptionInfo;
  const usedBytes = (sub?.upload ?? 0) + (sub?.download ?? 0);
  const totalBytes = sub?.total ?? 0;
  const remainingDays = formatRemainingDays(sub?.expire);

  const handlePing = async () => {
    if (!pingTarget || pinging) return;
    setPinging(true);
    try {
      await testNodeLatency(pingTarget.profileId, pingTarget.nodeId);
    } finally {
      setPinging(false);
    }
  };

  const handlePingSetup = async (setupId: string, setupName: string) => {
    if (setupPinging[setupId]) return;
    setSetupPinging((prev) => ({ ...prev, [setupId]: true }));
    try {
      const res = await testSetupLatency(setupId);
      setSetupLatencies((prev) => ({
        ...prev,
        [setupId]: { latencyMs: res.latencyMs ?? null, error: res.error },
      }));
      if (res.error) {
        showToast(`${setupName}: ${res.error}`, "error");
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setSetupLatencies((prev) => ({
        ...prev,
        [setupId]: { latencyMs: null, error: msg },
      }));
      showToast(`${setupName}: ${msg}`, "error");
    } finally {
      setSetupPinging((prev) => ({ ...prev, [setupId]: false }));
    }
  };

  const handleRefreshSub = async () => {
    if (!activeProfile?.url || updatingSub) return;
    setUpdatingSub(true);
    try {
      await updateProfileSubscription(activeProfile.id);
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setUpdatingSub(false);
    }
  };

  const handleRefreshSources = async () => {
    const sources = groupProfiles.filter((p) => p.url);
    if (sources.length === 0 || updatingSub) return;
    setUpdatingSub(true);
    try {
      for (const profile of sources) {
        await updateProfileSubscription(profile.id);
      }
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setUpdatingSub(false);
    }
  };

  const handleModeChange = async (mode: string) => {
    if (!mode || mode === settings.proxyMode) return;
    try {
      await saveSettings({ ...settings, proxyMode: mode as ProxyMode });
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const trimmedHost = listenHost.trim();
  const parsedMixedPort = Number(mixedPort);
  const parsedHttpPort = Number(httpPort);
  const validEndpoint =
    Boolean(defaultSetup) &&
    trimmedHost.length > 0 &&
    Number.isInteger(parsedMixedPort) &&
    parsedMixedPort >= 1 &&
    parsedMixedPort <= 65535 &&
    Number.isInteger(parsedHttpPort) &&
    parsedHttpPort >= 1 &&
    parsedHttpPort <= 65535 &&
    parsedMixedPort !== parsedHttpPort;
  const endpointDirty =
    Boolean(defaultSetup) &&
    (trimmedHost !== defaultSetup!.listenHost ||
      parsedMixedPort !== defaultSetup!.mixedPort ||
      parsedHttpPort !== defaultSetup!.httpPort);

  const handleSaveEndpoint = async () => {
    if (!defaultSetup || !validEndpoint || !endpointDirty || savingEndpoint) {
      return;
    }
    setSavingEndpoint(true);
    try {
      // An address of the network only works when the sharing with the
      // network is on. The setting is the master switch, so it is turned on
      // with the address that asks for it.
      if (hostWantsLan(trimmedHost) && !settings.allowLan) {
        await saveSettings({
          ...settings,
          allowLan: true,
          proxyListenHost: "0.0.0.0",
        });
      }
      await updateSetup({
        id: defaultSetup.id,
        name: defaultSetup.name,
        mixedPort: parsedMixedPort,
        httpPort: parsedHttpPort,
        clashApiPort: defaultSetup.clashApiPort,
        listenHost: trimmedHost,
        profileId: defaultSetup.profileId,
        groupId: defaultSetup.groupId,
        rules: defaultSetup.rules,
        regionPreset: defaultSetup.regionPreset,
        enabled: defaultSetup.enabled,
        autostart: defaultSetup.autostart,
        default: defaultSetup.default,
      });
      showToast("Local endpoint updated", "success");
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setSavingEndpoint(false);
    }
  };

  const copyEndpoint = async (label: string, port: number) => {
    const addr = `${effectiveListenHost}:${port}`;
    try {
      await navigator.clipboard.writeText(addr);
      setCopiedPort(label);
      if (copiedTimerRef.current !== null) {
        clearTimeout(copiedTimerRef.current);
      }
      copiedTimerRef.current = setTimeout(() => {
        copiedTimerRef.current = null;
        setCopiedPort(null);
      }, 1500);
    } catch {
      showToast("Could not copy endpoint to clipboard", "error");
    }
  };

  const groupMember = activeGroup?.servers.find((server) =>
    connection.status === "connected"
      ? server.nodeId === resolvedAutoNode?.nodeId
      : server.active
  ) ?? null;
  // The server that carries the traffic right now: the one the group points
  // at, the one the automatic selection picked, or the node of the active
  // profile. The ping has to measure that one, and only that one.
  const pingTarget = activeGroup
    ? groupMember
      ? { profileId: groupMember.profileId, nodeId: groupMember.nodeId }
      : null
    : settings.autoSelect
      ? resolvedAutoNode?.profileId
        ? {
            profileId: resolvedAutoNode.profileId,
            nodeId: resolvedAutoNode.nodeId,
          }
        : activeProfile && activeNode
          ? { profileId: activeProfile.id, nodeId: activeNode.id }
          : null
      : activeProfile && activeNode
        ? { profileId: activeProfile.id, nodeId: activeNode.id }
        : null;
  const activeLatencyMs = activeGroup
    ? (groupMember?.latencyMs ?? null)
    : settings.autoSelect
      ? (resolvedAutoNode?.latencyMs ?? activeNode?.latencyMs ?? null)
      : (activeNode?.latencyMs ?? null);
  const latency = latencyTone(activeLatencyMs);
  const groupProfiles = activeGroup
    ? activeGroup.group.profileIds
        .map((id) => profiles.find((p) => p.id === id))
        .filter((p): p is Profile => Boolean(p))
    : [];
  const activeServerLabel = activeGroup
    ? groupMember
      ? `${displayName(activeGroup.group.name)} · ${displayName(groupMember.name)}`
      : displayName(activeGroup.group.name)
    : settings.autoSelect
      ? resolvedAutoNodeName
        ? `Auto · ${displayName(resolvedAutoNodeName)}`
        : "Automatic recovery"
      : activeNode
        ? displayName(activeNode.name)
        : undefined;
  const activeServerTag = activeGroup
    ? "group"
    : settings.autoSelect
      ? settings.preferredCountry ?? "auto"
      : activeNode?.protocol;

  const copy = CONNECTION_COPY[connection.status] ?? CONNECTION_COPY.disconnected;
  const otherSetups = setups.filter((s) => s.id !== defaultSetup?.id);
  const coreLabel =
    settings.coreType === "xray"
      ? "xray"
      : settings.coreType === "pattCore"
        ? "pattcore"
        : "sing-box";

  return (
    <div className="flex h-full flex-col">
      <PageHeader
        title="Home"
        description="Open the tunnel, pick the server that carries your traffic, and watch it flow."
        actions={
          <>
            <Button
              type="button"
              variant="outline"
              onClick={() => setLeakModalOpen(true)}
            >
              <ShieldCheck data-icon="inline-start" />
              Leak test
            </Button>
            <Button
              type="button"
              variant="outline"
              onClick={() => setLanModalOpen(true)}
            >
              <QrCode data-icon="inline-start" />
              Share on LAN
            </Button>
            <Button
              type="button"
              variant="outline"
              onClick={() => setAddModalOpen(true)}
            >
              <Plus data-icon="inline-start" />
              Add profile
            </Button>
          </>
        }
      />

      <PageBody>
        <div className="mx-auto grid w-full max-w-6xl grid-cols-1 gap-6 px-4 py-6 sm:px-6 lg:grid-cols-[minmax(0,1fr)_336px] lg:gap-8">
          {/* ------------------------------------------------ stage */}
          <section className="flex flex-col gap-6">
            {!coreInfo.installed && (
              <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-warning/30 bg-warning-soft px-4 py-3">
                <div className="flex items-center gap-2.5 text-[13px]">
                  <AlertTriangle
                    className="size-4 shrink-0 text-warning"
                    strokeWidth={1.6}
                    aria-hidden="true"
                  />
                  <span>
                    The <span className="font-mono">{coreLabel}</span> core is
                    not installed yet.
                  </span>
                </div>
                <Button
                  type="button"
                  size="sm"
                  onClick={() => downloadCore(settings.coreType)}
                >
                  <Download data-icon="inline-start" />
                  Download {coreLabel}
                </Button>
              </div>
            )}

            <div className="flex flex-col items-center">
              <TunnelGauge
                status={connection.status}
                disabled={!activeProfile || !coreInfo.installed}
                onClick={toggleConnect}
              />

              <div className="mt-5 flex flex-col items-center gap-1.5 text-center">
                <div className="font-heading text-lg font-semibold tracking-tight">
                  {copy.title}
                </div>
                <p className="max-w-sm text-[13px] leading-relaxed text-muted-foreground">
                  {connection.error ?? copy.detail}
                </p>
              </div>

              {(activeGroup || settings.autoSelect || activeNode) && (
                <div className="mt-5 flex w-full max-w-md items-center justify-between gap-3 rounded-xl border border-hairline bg-card px-4 py-3 transition-colors hover:border-hairline-strong">
                  <button
                    type="button"
                    onClick={() => setActiveTab("proxies")}
                    className="flex min-w-0 flex-1 items-center gap-2.5 text-left"
                  >
                    <span className="flex min-w-0 items-center gap-2.5">
                      <span className="truncate text-sm font-medium">
                        {activeServerLabel}
                      </span>
                      <span className="shrink-0 rounded-[5px] bg-muted px-1.5 py-0.5 text-[10px] font-medium tracking-wide text-muted-foreground uppercase">
                        {activeServerTag}
                      </span>
                    </span>
                  </button>

                  <span className="flex shrink-0 items-center gap-3">
                    {pingTarget && (
                      <button
                        type="button"
                        onClick={() => void handlePing()}
                        aria-label="Measure the latency of the active server"
                        title="Measure the latency of the active server"
                        className="flex items-center gap-2 rounded-md px-1.5 py-1 font-mono text-xs tabular-nums transition-colors hover:bg-muted"
                      >
                        <SignalBars latencyMs={activeLatencyMs} />
                        <span className={latency.colorClass}>
                          {pinging ? "···" : latency.label}
                        </span>
                      </button>
                    )}
                    <button
                      type="button"
                      onClick={() => setActiveTab("proxies")}
                      aria-label="Show the active server"
                      className="flex items-center rounded-md"
                    >
                      <ChevronRight
                        className="size-4 shrink-0 text-muted-foreground"
                        strokeWidth={1.6}
                        aria-hidden="true"
                      />
                    </button>
                  </span>
                </div>
              )}
            </div>

            {/* ------------------------------------------- controls */}
            <div className="grid gap-4 sm:grid-cols-2">
              <Card className="h-full gap-0 shadow-none">
                <CardHeader className="pb-3">
                  <CardTitle className="text-sm">Proxy mode</CardTitle>
                  <CardDescription className="text-[13px]">
                    How the tunnel takes over the system traffic.
                  </CardDescription>
                </CardHeader>
                <CardContent className="flex flex-1 flex-col">
                  <ToggleGroup
                    type="single"
                    variant="outline"
                    orientation="vertical"
                    value={settings.proxyMode}
                    onValueChange={handleModeChange}
                    className="w-full flex-col items-stretch gap-2"
                  >
                    {PROXY_MODES.map((mode) => (
                      <ToggleGroupItem
                        key={mode.id}
                        value={mode.id}
                        className="h-auto w-full items-start justify-start gap-2.5 whitespace-normal px-2.5 py-2 text-left"
                      >
                        <span className="grid size-7 shrink-0 place-items-center rounded-md bg-muted text-muted-foreground transition-colors group-data-[state=on]/toggle:bg-primary-soft group-data-[state=on]/toggle:text-primary-soft-foreground">
                          <mode.icon className="size-4" strokeWidth={1.8} aria-hidden="true" />
                        </span>
                        <span className="min-w-0 flex-1">
                          <span className="block text-[13px] font-medium leading-tight">
                            {mode.label}
                          </span>
                          <span className="mt-0.5 block text-[11px] font-normal leading-snug text-muted-foreground">
                            {mode.hint}
                          </span>
                        </span>
                        <Check
                          className="mt-0.5 size-4 shrink-0 text-primary-strong opacity-0 transition-opacity group-data-[state=on]/toggle:opacity-100"
                          strokeWidth={2.4}
                          aria-hidden="true"
                        />
                      </ToggleGroupItem>
                    ))}
                  </ToggleGroup>
                </CardContent>
              </Card>

              <Card className="h-full gap-0 shadow-none">
                <CardHeader className="pb-3">
                  <CardTitle className="text-sm">Local endpoints</CardTitle>
                  <CardDescription className="text-[13px]">
                    Listen address and ports for the default connection.
                  </CardDescription>
                </CardHeader>
                <CardContent className="flex flex-col gap-3">
                  <div className="flex flex-wrap gap-2">
                    {(
                      [
                        {
                          id: "socks",
                          label: "SOCKS",
                          port: defaultSetup?.mixedPort ?? settings.mixedPort,
                        },
                        {
                          id: "http",
                          label: "HTTP",
                          port: defaultSetup?.httpPort ?? settings.httpPort,
                        },
                      ] as const
                    ).map((endpoint) => (
                      <button
                        key={endpoint.id}
                        type="button"
                        onClick={() => copyEndpoint(endpoint.id, endpoint.port)}
                        className="flex items-center gap-2 rounded-lg border border-hairline bg-field px-3 py-1.5 font-mono text-xs tabular-nums transition-colors hover:border-hairline-strong"
                      >
                        <span className="text-muted-foreground">{endpoint.label}</span>
                        <span>
                          {effectiveListenHost}:{endpoint.port}
                        </span>
                        {copiedPort === endpoint.id ? (
                          <Check className="size-3.5 text-success" strokeWidth={2} aria-hidden="true" />
                        ) : (
                          <Copy className="size-3.5 text-muted-foreground" strokeWidth={1.6} aria-hidden="true" />
                        )}
                      </button>
                    ))}
                  </div>

                  <div className="space-y-2 border-t border-hairline pt-3">
                    <div className="space-y-1">
                      <div className="flex items-center justify-between">
                        <Label htmlFor="home-listen-host" className="text-xs">
                          Listen IP
                        </Label>
                        <div className="flex gap-1">
                          <button
                            type="button"
                            onClick={() => setListenHost("127.0.0.1")}
                            className="rounded border border-hairline px-1.5 py-0.5 font-mono text-[11px] text-muted-foreground hover:bg-accent hover:text-foreground"
                          >
                            127.0.0.1
                          </button>
                          <button
                            type="button"
                            onClick={() => setListenHost("0.0.0.0")}
                            className="rounded border border-hairline px-1.5 py-0.5 font-mono text-[11px] text-muted-foreground hover:bg-accent hover:text-foreground"
                          >
                            0.0.0.0
                          </button>
                        </div>
                      </div>
                      <Input
                        id="home-listen-host"
                        className="h-8 font-mono text-xs"
                        value={listenHost}
                        placeholder="127.0.0.1"
                        onChange={(e) => setListenHost(e.target.value)}
                      />
                      {!settings.allowLan && (
                        <p className="text-[11px] text-muted-foreground">
                          LAN sharing is off, so the proxy only listens on
                          127.0.0.1.
                        </p>
                      )}
                    </div>

                    <div className="grid grid-cols-2 gap-2">
                      <div className="space-y-1">
                        <Label htmlFor="home-mixed-port" className="text-xs">
                          SOCKS port
                        </Label>
                        <Input
                          id="home-mixed-port"
                          type="number"
                          min={1}
                          max={65535}
                          className="h-8 font-mono text-xs tabular-nums"
                          value={mixedPort}
                          onChange={(e) => setMixedPort(e.target.value)}
                        />
                      </div>
                      <div className="space-y-1">
                        <Label htmlFor="home-http-port" className="text-xs">
                          HTTP port
                        </Label>
                        <Input
                          id="home-http-port"
                          type="number"
                          min={1}
                          max={65535}
                          className="h-8 font-mono text-xs tabular-nums"
                          value={httpPort}
                          onChange={(e) => setHttpPort(e.target.value)}
                        />
                      </div>
                    </div>

                    <div className="flex items-center justify-end pt-1">
                      <Button
                        type="button"
                        size="sm"
                        disabled={!validEndpoint || !endpointDirty || savingEndpoint}
                        onClick={() => void handleSaveEndpoint()}
                      >
                        {savingEndpoint ? "Saving..." : "Save endpoint"}
                      </Button>
                    </div>
                  </div>
                </CardContent>
              </Card>
            </div>

            {/* ------------------------------------------ other setups */}
            {otherSetups.length > 0 && (
              <Card className="gap-0 shadow-none">
                <CardHeader className="pb-3">
                  <CardTitle className="text-sm">Other setups</CardTitle>
                  <CardDescription className="text-[13px]">
                    Extra endpoints for the applications that need their own
                    route.
                  </CardDescription>
                </CardHeader>
                <CardContent className="flex flex-col gap-2">
                  {otherSetups.map((setup) => {
                    const running =
                      setup.status === "connected" ||
                      setup.status === "connecting";
                    return (
                      <div
                        key={setup.id}
                        className="flex flex-wrap items-center justify-between gap-x-3 gap-y-2 rounded-lg border border-hairline bg-field px-3 py-2"
                      >
                        <div className="min-w-0">
                          <div className="truncate text-[13px] font-medium">
                            {setup.name}
                          </div>
                          <div className="truncate font-mono text-[11px] text-muted-foreground">
                            :{setup.mixedPort}
                            {setup.activeNodeName
                              ? ` · ${setup.activeNodeName}`
                              : ""}
                          </div>
                        </div>
                        <div className="flex shrink-0 items-center gap-2">
                          {(() => {
                            const isPinging = Boolean(setupPinging[setup.id]);
                            const measured = setupLatencies[setup.id];
                            const tone = latencyTone(measured?.latencyMs);
                            const label = isPinging
                              ? "···"
                              : measured?.error
                                ? "Error"
                                : measured
                                  ? tone.label
                                  : "Ping";
                            const colorClass = measured?.error
                              ? "text-danger"
                              : measured
                                ? tone.colorClass
                                : "text-muted-foreground";
                            return (
                              <button
                                type="button"
                                onClick={() =>
                                  void handlePingSetup(setup.id, setup.name)
                                }
                                disabled={isPinging}
                                aria-label={`Test latency of ${setup.name}`}
                                title={
                                  measured?.error
                                    ? measured.error
                                    : `Test ${setup.name}`
                                }
                                className="flex items-center gap-2 rounded-md px-1.5 py-1 font-mono text-xs tabular-nums transition-colors hover:bg-muted"
                              >
                                <SignalBars latencyMs={measured?.latencyMs} />
                                <span className={colorClass}>{label}</span>
                              </button>
                            );
                          })()}
                          <StatusChip status={setup.status} />
                          <Button
                            type="button"
                            size="sm"
                            variant={running ? "outline" : "default"}
                            onClick={() =>
                              running
                                ? void disconnectSetup(setup.id)
                                : void connectSetup(setup.id)
                            }
                          >
                            {running ? (
                              <Power data-icon="inline-start" />
                            ) : (
                              <Play data-icon="inline-start" />
                            )}
                            {running ? "Stop" : "Start"}
                          </Button>
                          <Button
                            type="button"
                            size="icon-sm"
                            variant="ghost"
                            aria-label={`Delete ${setup.name}`}
                            title={`Delete ${setup.name}`}
                            onClick={() =>
                              void deleteSetup(setup.id).catch((err) =>
                                showToast(String(err), "error")
                              )
                            }
                            className="text-muted-foreground hover:text-danger"
                          >
                            <Trash2 className="size-4" strokeWidth={1.5} />
                          </Button>
                        </div>
                      </div>
                    );
                  })}
                </CardContent>
              </Card>
            )}
          </section>

          {/* ------------------------------------------------ aside */}
          <aside className="flex flex-col gap-4">
            <Card className="gap-0 shadow-none">
              <CardHeader className="pb-3">
                <CardTitle className="text-sm">
                  {activeGroup ? "Active group" : "Active profile"}
                </CardTitle>
                <CardDescription className="text-[13px]">
                  {activeGroup
                    ? "The group the tunnel draws its servers from."
                    : "The subscription the tunnel draws its servers from."}
                </CardDescription>
              </CardHeader>
              <CardContent className="flex flex-col gap-4">
                {activeGroup ? (
                  <>
                    <div className="flex items-start justify-between gap-2">
                      {groups.length > 0 ? (
                        <SelectField
                          value={activeGroup.group.id}
                          onValueChange={(id) =>
                            void setActiveGroup(id === NO_GROUP ? null : id).catch(
                              (err) => showToast(String(err), "error")
                            )
                          }
                          options={[
                            ...groups.map((view) => ({
                              value: view.group.id,
                              label: view.group.name,
                            })),
                            ...(groups.length > 1
                              ? [{ value: NO_GROUP, label: "No group (use the profile)" }]
                              : []),
                          ]}
                          className="h-8 min-w-0 flex-1"
                          ariaLabel="Active group"
                        />
                      ) : (
                        <div className="min-w-0 flex-1 truncate text-sm font-medium">
                          {displayName(activeGroup.group.name)}
                        </div>
                      )}

                      {groupProfiles.some((p) => p.url) && (
                        <Button
                          type="button"
                          variant="ghost"
                          size="icon-sm"
                          aria-label="Update subscriptions"
                          title="Update the subscriptions of this group"
                          onClick={handleRefreshSources}
                          disabled={updatingSub}
                          className="text-muted-foreground hover:text-foreground"
                        >
                          <RefreshCw
                            className={updatingSub ? "animate-spin" : undefined}
                            aria-hidden="true"
                          />
                        </Button>
                      )}
                    </div>

                    <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-[12px] tabular-nums text-muted-foreground">
                      <span>{groupKindLabel(activeGroup.group.kind)}</span>
                      <span aria-hidden="true">·</span>
                      <span>
                        {activeGroup.servers.length} candidates
                      </span>
                    </div>

                    {groupMember && (
                      <div className="flex items-center justify-between gap-3 rounded-lg border border-hairline bg-field px-3 py-2">
                        <span className="truncate text-[13px]">
                          {groupMember.name}
                        </span>
                        <span
                          className={`shrink-0 font-mono text-[11px] tabular-nums ${latencyTone(groupMember.latencyMs).colorClass}`}
                        >
                          {latencyTone(groupMember.latencyMs).label}
                        </span>
                      </div>
                    )}

                    {activeGroup.needsReconnect && (
                      <p className="text-[12px] leading-relaxed text-warning">
                        The server this group points at is not in the running
                        configuration yet. Reconnect to use it.
                      </p>
                    )}

                    {groupProfiles.length > 0 && (
                      <div className="flex flex-col gap-3">
                        {groupProfiles.map((profile) => {
                          const info = profile.subscriptionInfo;
                          const used = (info?.upload ?? 0) + (info?.download ?? 0);
                          const total = info?.total ?? 0;
                          if (total <= 0) return null;
                          return (
                            <div key={profile.id} className="flex flex-col gap-1.5">
                              <div className="flex items-center justify-between gap-2 text-[11px]">
                                <span className="truncate text-muted-foreground">
                                  {displayName(profile.name)}
                                </span>
                                {formatRemainingDays(profile.subscriptionInfo?.expire) && (
                                  <span className="shrink-0 tabular-nums text-muted-foreground">
                                    {formatRemainingDays(profile.subscriptionInfo?.expire)}
                                  </span>
                                )}
                              </div>
                              <UsageMeter
                                used={used}
                                total={total}
                                formatBytes={formatBytes}
                              />
                            </div>
                          );
                        })}
                      </div>
                    )}
                  </>
                ) : activeProfile ? (
                  <>
                    <div className="flex items-start justify-between gap-2">
                      {profiles.length > 1 ? (
                        <SelectField
                          value={activeProfile.id}
                          onValueChange={(id) =>
                            void setActiveProfile(id).catch((err) =>
                              showToast(String(err), "error")
                            )
                          }
                          options={profiles.map((profile) => ({
                            value: profile.id,
                            label: profile.name,
                          }))}
                          className="h-8 min-w-0 flex-1"
                          ariaLabel="Active profile"
                        />
                      ) : (
                        <div className="min-w-0 flex-1 truncate text-sm font-medium">
                          {activeProfile.name}
                        </div>
                      )}

                      {activeProfile.url && (
                        <Button
                          type="button"
                          variant="ghost"
                          size="icon-sm"
                          aria-label="Update subscription"
                          title="Update subscription"
                          onClick={handleRefreshSub}
                          disabled={updatingSub}
                          className="text-muted-foreground hover:text-foreground"
                        >
                          <RefreshCw
                            className={updatingSub ? "animate-spin" : undefined}
                            aria-hidden="true"
                          />
                        </Button>
                      )}
                    </div>

                    <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-[12px] tabular-nums text-muted-foreground">
                      <span>{activeProfile.nodes.length} servers</span>
                      {remainingDays && <span>{remainingDays}</span>}
                    </div>

                    {totalBytes > 0 && (
                      <UsageMeter
                        used={usedBytes}
                        total={totalBytes}
                        formatBytes={formatBytes}
                      />
                    )}
                  </>
                ) : (
                  <div className="flex flex-col items-start gap-3">
                    <p className="text-[13px] leading-relaxed text-muted-foreground">
                      No profile yet. Import a subscription link or paste proxy
                      links to get started.
                    </p>
                    <Button
                      type="button"
                      size="sm"
                      onClick={() => setAddModalOpen(true)}
                    >
                      <Plus data-icon="inline-start" />
                      Add profile
                    </Button>
                  </div>
                )}
              </CardContent>
            </Card>

            <Card className="gap-0 shadow-none">
              <CardHeader className="pb-3">
                <CardTitle className="text-sm">Traffic</CardTitle>
                <CardDescription className="text-[13px]">
                  Live throughput over the open tunnel.
                </CardDescription>
              </CardHeader>
              <CardContent className="flex flex-col gap-4">
                {settings.enableThroughputChart && (
                  <ThroughputChart down={stats.downSpeed} up={stats.upSpeed} />
                )}

                <div className="grid grid-cols-2 gap-3">
                  <div>
                    <div className="text-[11px] text-muted-foreground">Down</div>
                    <div className="font-mono text-sm tabular-nums">
                      {formatSpeed(stats.downSpeed)}
                    </div>
                  </div>
                  <div>
                    <div className="text-[11px] text-muted-foreground">Up</div>
                    <div className="font-mono text-sm tabular-nums">
                      {formatSpeed(stats.upSpeed)}
                    </div>
                  </div>
                </div>

                <div className="flex items-center justify-between border-t border-hairline pt-3 text-[12px] tabular-nums text-muted-foreground">
                  <span>{formatBytes(stats.totalDown + stats.totalUp)} total</span>
                  <span>{formatDuration(stats.uptimeSecs)} uptime</span>
                </div>
              </CardContent>
            </Card>
          </aside>
        </div>
      </PageBody>
      <LeakTestModal
        open={leakModalOpen}
        onOpenChange={setLeakModalOpen}
        setupId={defaultSetup?.id}
      />
      <LanShareModal
        open={lanModalOpen}
        onOpenChange={setLanModalOpen}
        setupId={defaultSetup?.id}
      />
    </div>
  );
}
