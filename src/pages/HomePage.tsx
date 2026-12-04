import { useState } from "react"
import {
  AlertTriangle,
  Check,
  ChevronRight,
  Copy,
  Download,
  Plus,
  RefreshCw,
} from "lucide-react"
import { PageBody, PageHeader } from "../components/PageHeader"
import { SignalBars } from "../components/SignalBars"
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
import { Label } from "../components/ui/label"
import { SelectField } from "../components/SelectField"
import { ToggleGroup, ToggleGroupItem } from "../components/ui/toggle-group"
import {
  formatBytes,
  formatDuration,
  formatRemainingDays,
  formatSpeed,
  latencyTone,
  CONNECTION_COPY,
} from "../lib/format";
import { useLumina } from "../store/useLuminaStore";
import type { ChainStatus, ProxyMode } from "../types/lumina";

const PROXY_MODES: { id: ProxyMode; label: string; hint: string }[] = [
  { id: "systemProxy", label: "System proxy", hint: "Route the system browser and apps" },
  { id: "proxyOnly", label: "Proxy only", hint: "Only apps that use the local ports" },
  { id: "tun", label: "TUN", hint: "Capture every interface, including UDP" },
];

export function HomePage() {
  const {
    profiles,
    activeProfile,
    activeNode,
    activeGroup,
    connection,
    resolvedAutoNodeName,
    settings,
    stats,
    coreInfo,
    toggleConnect,
    setActiveProfile,
    testNodeLatency,
    updateProfileSubscription,
    saveSettings,
    downloadCore,
    setAddModalOpen,
    setActiveTab,
    showToast,
  } = useLumina();

  const [pinging, setPinging] = useState(false);
  const [updatingSub, setUpdatingSub] = useState(false);
  const [copiedPort, setCopiedPort] = useState<string | null>(null);

  const sub = activeProfile?.subscriptionInfo;
  const usedBytes = (sub?.upload ?? 0) + (sub?.download ?? 0);
  const totalBytes = sub?.total ?? 0;
  const remainingDays = formatRemainingDays(sub?.expire);

  const handlePing = async () => {
    if (!activeProfile || !activeNode || pinging) return;
    setPinging(true);
    try {
      await testNodeLatency(activeProfile.id, activeNode.id);
    } finally {
      setPinging(false);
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

  const handleModeChange = async (mode: string) => {
    if (!mode || mode === settings.proxyMode) return;
    try {
      await saveSettings({ ...settings, proxyMode: mode as ProxyMode });
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const handleQuickChain = async (target: ChainStatus) => {
    const next = settings.chainStatus === target ? "none" : target;
    const needsWarp =
      (next === "extraSecurity" && settings.extraSecurityMode === "warp") ||
      (next === "unblocker" && settings.unblockerMode === "warp");

    if (next !== "none" && needsWarp && !settings.warpConfig) {
      await saveSettings({ ...settings, chainStatus: next });
      setActiveTab("chain");
      showToast("Register a free WARP account in Chain to activate this hop", "info");
      return;
    }

    try {
      await saveSettings({ ...settings, chainStatus: next });
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const copyEndpoint = (label: string, port: number) => {
    const addr = `127.0.0.1:${port}`;
    navigator.clipboard.writeText(addr);
    setCopiedPort(label);
    setTimeout(() => setCopiedPort(null), 1500);
  };

  const latency = latencyTone(activeNode?.latencyMs);
  const groupMember = activeGroup?.servers.find((s) => s.active) ?? null;
  const activeServerLabel = activeGroup
    ? groupMember
      ? `${activeGroup.group.name} · ${groupMember.name}`
      : `${activeGroup.group.name} · Auto`
    : settings.autoSelect
      ? resolvedAutoNodeName
        ? `Auto · ${resolvedAutoNodeName}`
        : "Auto (best answer)"
      : activeNode?.name;
  const activeServerTag = activeGroup
    ? activeGroup.group.kind === "select"
      ? "group"
      : "auto"
    : settings.autoSelect
      ? settings.preferredCountry ?? "ALL"
      : activeNode?.protocol;

  const copy = CONNECTION_COPY[connection.status] ?? CONNECTION_COPY.disconnected;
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
                <button
                  type="button"
                  onClick={() => setActiveTab("proxies")}
                  className="mt-5 flex w-full max-w-md items-center justify-between gap-3 rounded-xl border border-hairline bg-card px-4 py-3 text-left transition-colors hover:border-hairline-strong"
                >
                  <span className="flex min-w-0 items-center gap-2.5">
                    <span className="truncate text-sm font-medium">
                      {activeServerLabel}
                    </span>
                    <span className="shrink-0 rounded-[5px] bg-muted px-1.5 py-0.5 text-[10px] font-medium tracking-wide text-muted-foreground uppercase">
                      {activeServerTag}
                    </span>
                  </span>

                  <span className="flex shrink-0 items-center gap-3">
                    {activeNode && (
                      <span
                        role="button"
                        tabIndex={0}
                        onClick={(e) => {
                          e.stopPropagation();
                          void handlePing();
                        }}
                        onKeyDown={(e) => {
                          if (e.key === "Enter" || e.key === " ") {
                            e.stopPropagation();
                            e.preventDefault();
                            void handlePing();
                          }
                        }}
                        title="Measure the latency of the active server"
                        className="flex items-center gap-2 rounded-md px-1.5 py-1 font-mono text-xs tabular-nums transition-colors hover:bg-muted"
                      >
                        <SignalBars latencyMs={activeNode.latencyMs} />
                        <span className={latency.colorClass}>
                          {pinging ? "···" : latency.label}
                        </span>
                      </span>
                    )}
                    <ChevronRight
                      className="size-4 shrink-0 text-muted-foreground"
                      strokeWidth={1.6}
                      aria-hidden="true"
                    />
                  </span>
                </button>
              )}
            </div>

            {/* ------------------------------------------- controls */}
            <div className="grid gap-4 sm:grid-cols-2">
              <Card className="gap-0 py-0 shadow-none">
                <CardHeader className="pb-3">
                  <CardTitle className="text-sm">Proxy mode</CardTitle>
                  <CardDescription className="text-[13px]">
                    How the tunnel takes over the system traffic.
                  </CardDescription>
                </CardHeader>
                <CardContent>
                  <ToggleGroup
                    type="single"
                    variant="outline"
                    value={settings.proxyMode}
                    onValueChange={handleModeChange}
                    className="w-full [&>*]:flex-1"
                  >
                    {PROXY_MODES.map((mode) => (
                      <ToggleGroupItem
                        key={mode.id}
                        value={mode.id}
                        title={mode.hint}
                        className="h-8 text-[13px]"
                      >
                        {mode.label}
                      </ToggleGroupItem>
                    ))}
                  </ToggleGroup>
                </CardContent>
              </Card>

              <Card className="gap-0 py-0 shadow-none">
                <CardHeader className="pb-3">
                  <CardTitle className="text-sm">Chain hops</CardTitle>
                  <CardDescription className="text-[13px]">
                    Extra hops before or after the main profile.
                  </CardDescription>
                </CardHeader>
                <CardContent className="flex flex-col gap-2">
                  {(
                    [
                      {
                        id: "extraSecurity" as const,
                        label: "Extra security",
                        mode: settings.extraSecurityMode,
                        activeClass: "border-success/40 bg-success-soft text-success",
                      },
                      {
                        id: "unblocker" as const,
                        label: "Unblocker",
                        mode: settings.unblockerMode,
                        activeClass: "border-warning/40 bg-warning-soft text-warning",
                      },
                    ] as const
                  ).map((item) => {
                    const active = settings.chainStatus === item.id;
                    return (
                      <button
                        key={item.id}
                        type="button"
                        aria-pressed={active}
                        onClick={() => handleQuickChain(item.id)}
                        className={`flex items-center justify-between gap-3 rounded-lg border px-3 py-2 text-[13px] transition-colors ${
                          active
                            ? item.activeClass
                            : "border-hairline text-muted-foreground hover:border-hairline-strong hover:text-foreground"
                        }`}
                      >
                        <span className="flex items-center gap-2">
                          <span
                            className={`size-1.5 rounded-full ${
                              active ? "bg-current" : "bg-hairline-strong"
                            }`}
                            aria-hidden="true"
                          />
                          {item.label}
                        </span>
                        <span className="font-mono text-[11px] uppercase opacity-80">
                          {item.mode}
                        </span>
                      </button>
                    );
                  })}
                </CardContent>
              </Card>
            </div>

            {/* ------------------------------------- local endpoints */}
            <Card className="gap-0 py-0 shadow-none">
              <CardHeader className="pb-3">
                <CardTitle className="text-sm">Local endpoints</CardTitle>
                <CardDescription className="text-[13px]">
                  Point another app at these ports to send its traffic through
                  the tunnel.
                </CardDescription>
              </CardHeader>
              <CardContent className="flex flex-wrap gap-2">
                {(
                  [
                    { id: "socks", label: "SOCKS", port: settings.mixedPort },
                    { id: "http", label: "HTTP", port: settings.httpPort },
                    { id: "clash", label: "Clash API", port: settings.clashApiPort },
                  ] as const
                ).map((endpoint) => (
                  <button
                    key={endpoint.id}
                    type="button"
                    onClick={() => copyEndpoint(endpoint.id, endpoint.port)}
                    className="flex items-center gap-2 rounded-lg border border-hairline bg-field px-3 py-1.5 font-mono text-xs tabular-nums transition-colors hover:border-hairline-strong"
                  >
                    <span className="text-muted-foreground">{endpoint.label}</span>
                    <span>:{endpoint.port}</span>
                    {copiedPort === endpoint.id ? (
                      <Check className="size-3.5 text-success" strokeWidth={2} aria-hidden="true" />
                    ) : (
                      <Copy className="size-3.5 text-muted-foreground" strokeWidth={1.6} aria-hidden="true" />
                    )}
                  </button>
                ))}
              </CardContent>
            </Card>
          </section>

          {/* ------------------------------------------------ aside */}
          <aside className="flex flex-col gap-4">
            <Card className="gap-0 py-0 shadow-none">
              <CardHeader className="pb-3">
                <CardTitle className="text-sm">Active profile</CardTitle>
                <CardDescription className="text-[13px]">
                  The subscription the tunnel draws its servers from.
                </CardDescription>
              </CardHeader>
              <CardContent className="flex flex-col gap-4">
                {activeProfile ? (
                  <>
                    <div className="flex items-start justify-between gap-2">
                      {profiles.length > 1 ? (
                        <SelectField
                          value={activeProfile.id}
                          onValueChange={(id) => setActiveProfile(id)}
                          options={profiles.map((profile) => ({
                            value: profile.id,
                            label: profile.name,
                          }))}
                          className="h-8 min-w-0 flex-1"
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

            <Card className="gap-0 py-0 shadow-none">
              <CardHeader className="pb-3">
                <CardTitle className="text-sm">Traffic</CardTitle>
                <CardDescription className="text-[13px]">
                  Live throughput over the open tunnel.
                </CardDescription>
              </CardHeader>
              <CardContent className="flex flex-col gap-4">
                <ThroughputChart down={stats.downSpeed} up={stats.upSpeed} />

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

                <Label className="sr-only">Traffic chart</Label>
              </CardContent>
            </Card>
          </aside>
        </div>
      </PageBody>
    </div>
  );
}
