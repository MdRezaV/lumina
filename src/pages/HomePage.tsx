import { useState, type CSSProperties } from "react";
import {
  ArrowDown,
  ArrowUp,
  ChevronRight,
  Clock3,
  Download,
  Globe,
  Layers,
  LoaderCircle,
  Plug,
  Plus,
  Power,
  QrCode,
  RefreshCw,
  Server,
  ShieldCheck,
  Trash2,
  Waypoints,
  Workflow,
} from "lucide-react";
import { LanShareModal } from "@/components/LanShareModal";
import { LeakTestModal } from "@/components/LeakTestModal";
import { LocalEndpoint } from "@/components/LocalEndpoint";
import { PageBody, PageHeader } from "@/components/PageHeader";
import { protocolLabel } from "@/components/ProtocolBadge";
import { SelectField } from "@/components/SelectField";
import { SignalBars } from "@/components/SignalBars";
import { STATUS_LABEL, StatusChip, StatusDot } from "@/components/Status";
import { TunnelGauge, TunnelLines } from "@/components/TunnelGauge";
import { ThroughputChart } from "@/components/ThroughputChart";
import { UsageMeter } from "@/components/UsageMeter";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from "@/components/ui/alert-dialog";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import {
  displayName,
  formatBytes,
  formatDuration,
  formatRemainingDays,
  formatSpeed,
  latencyTone,
} from "@/lib/format";
import { useLuminaStats } from "@/store/liveStore";
import { useLumina } from "@/store/useLuminaStore";
import type { LatencyTestResult, ProxyMode, SetupView } from "@/types/lumina";

const MODES = [
  { id: "systemProxy", label: "System proxy", hint: "Apps using your system proxy", icon: Globe },
  { id: "proxyOnly", label: "Proxy only", hint: "Apps configured to use the local port", icon: Plug },
  { id: "tun", label: "TUN", hint: "Route traffic through a virtual network interface", icon: Waypoints },
] as const;

function ModeSelector() {
  const { settings, saveSettings, showToast } = useLumina();
  const [pending, setPending] = useState<ProxyMode | null>(null);
  const mode = pending ?? settings.proxyMode;
  return (
    <div className="min-w-0">
      <ToggleGroup
        type="single"
        value={mode}
        disabled={!!pending}
        aria-label="Proxy mode"
        className="w-full gap-1 bg-muted p-1"
        onValueChange={async (next) => {
          if (!next || pending || next === settings.proxyMode) return;
          setPending(next as ProxyMode);
          try {
            await saveSettings({ proxyMode: next as ProxyMode });
          } catch (err) {
            showToast(String(err), "error");
          } finally {
            setPending(null);
          }
        }}
      >
        {MODES.map(({ id, icon: Icon, label, hint }) => (
          <ToggleGroupItem
            key={id}
            value={id}
            title={hint}
            className="h-8 flex-auto gap-1.5 px-1.5 text-xs text-muted-foreground data-[state=on]:bg-card data-[state=on]:font-bold data-[state=on]:text-primary-strong data-[state=on]:shadow-xs"
          >
            <Icon className="hidden size-3.5 @sm:block" />
            {label}
          </ToggleGroupItem>
        ))}
      </ToggleGroup>
      <p className="mt-1.5 pl-1 text-xs text-muted-foreground" role="status">
        {pending ? "Applying mode…" : MODES.find((m) => m.id === mode)?.hint}
      </p>
    </div>
  );
}

function Uptime() {
  const stats = useLuminaStats();
  return (
    <span className="inline-flex items-center gap-1.5 tabular-nums">
      <Clock3 className="size-3.5" aria-hidden="true" />
      {formatDuration(stats.uptimeSecs)}
    </span>
  );
}

function RoutePicker() {
  const {
    activeGroup,
    activeProfile,
    activeNode,
    settings,
    resolvedAutoNode,
    connection,
    setActiveTab,
    testNodeLatency,
    setAddModalOpen,
  } = useLumina();
  const [pinging, setPinging] = useState(false);
  const connected = connection.status === "connected";
  const automatic = !!activeGroup || settings.autoSelect;
  const member = activeGroup?.servers.find((s) =>
    connected ? s.nodeId === resolvedAutoNode?.nodeId : s.active,
  );
  const target =
    automatic && connected
      ? resolvedAutoNode
      : activeGroup
        ? member
        : !automatic && activeNode && activeProfile
          ? {
              nodeId: activeNode.id,
              profileId: activeProfile.id,
              name: activeNode.name,
              latencyMs: activeNode.latencyMs,
            }
          : null;
  const label =
    target?.name || activeGroup?.group.name || (automatic ? "Automatic selection" : "Choose a server");
  const protocol =
    member?.protocol ??
    (automatic ? activeProfile?.nodes.find((n) => n.id === target?.nodeId)?.protocol : activeNode?.protocol);
  const latency = latencyTone(target?.latencyMs);
  if (!activeGroup && !activeProfile)
    return (
      <Button onClick={() => setAddModalOpen(true)}>
        <Plus />
        Add your first profile
      </Button>
    );
  return (
    <div className="inline-flex max-w-full items-center rounded-xl border border-hairline-strong bg-card text-sm">
      <button
        type="button"
        className="flex min-w-0 items-center gap-2.5 rounded-xl px-3 py-2.5 text-left hover:bg-field"
        title={label}
        onClick={() => setActiveTab("proxies")}
      >
        <Server className="size-4 shrink-0 text-primary-strong" />
        <span className="truncate font-semibold">{displayName(label)}</span>
        {protocol && (
          <span className="hidden text-xs text-muted-foreground @2xl:block">{protocolLabel(protocol)}</span>
        )}
        <ChevronRight className="size-4 shrink-0 text-muted-foreground" />
      </button>
      {target?.profileId && (
        <button
          type="button"
          onClick={async () => {
            if (!target.profileId || pinging) return;
            setPinging(true);
            try {
              await testNodeLatency(target.profileId, target.nodeId);
            } finally {
              setPinging(false);
            }
          }}
          disabled={pinging}
          aria-label={`Measure latency of ${label}`}
          title="Measure latency"
          className="flex shrink-0 items-center gap-2 border-l border-hairline px-3 py-1.5 text-xs font-semibold tabular-nums hover:text-primary-strong"
        >
          <SignalBars latencyMs={target.latencyMs} />
          <span className={latency.colorClass}>
            {pinging ? "Testing…" : target.latencyMs == null ? "Ping" : latency.label}
          </span>
        </button>
      )}
    </div>
  );
}

function TunnelPanel() {
  const {
    activeProfile,
    activeGroup,
    toggling,
    feedInterrupted,
    connection,
    settings,
    defaultSetup,
    coreInfo,
    toggleConnect,
    setActiveTab,
    downloadCore,
  } = useLumina();
  const [downloading, setDownloading] = useState(false);
  const status = connection.status;
  const connected = status === "connected";
  const coreType = connected ? (defaultSetup?.coreType ?? settings.coreType) : settings.coreType;
  const core = { singBox: "sing-box", pattCore: "PattCore", xray: "Xray", leaf: "Leaf", mihomo: "Mihomo", concord: "Concord" }[coreType];
  const ready = (activeGroup?.servers.length ?? activeProfile?.nodes.length ?? 0) > 0;
  const color =
    feedInterrupted || status === "connecting" || status === "disconnecting"
      ? "warning"
      : connected
        ? "success"
        : status === "error"
          ? "danger"
          : "primary-strong";

  return (
    <Card
      className="gap-0 py-0"
      style={
        {
          "--tunnel-color": `var(--${color === "primary-strong" ? color : "status-" + color})`,
        } as CSSProperties
      }
    >
      <div className="tunnel-stage relative isolate flex min-h-48 flex-col-reverse items-center justify-between gap-7 px-4 py-7 @lg:flex-row @lg:gap-4 @lg:py-6 @xl:px-7">
        <TunnelLines />
        <div className="relative min-w-0 max-w-full text-center @lg:w-[61%] @lg:text-left">
          <div role="status" className="flex items-center justify-center gap-3 @lg:justify-start">
            {!feedInterrupted && <StatusDot status={status} className="size-2.5" />}
            <h2 className="text-[28px] leading-tight font-bold tracking-tight @xl:text-[34px]">
              {feedInterrupted ? "Status unknown" : STATUS_LABEL[status]}
            </h2>
          </div>
          <div className="mt-2 mb-5 flex flex-wrap items-center justify-center gap-x-3 gap-y-1 text-[13px] text-muted-foreground @lg:justify-start">
            {feedInterrupted ? (
              "Waiting for the service"
            ) : connected ? (
              <Uptime />
            ) : !ready ? (
              "Add a profile to connect"
            ) : status === "error" ? (
              "Check the route and try again"
            ) : (
              "Default tunnel"
            )}
            <span className="border-l border-hairline-strong pl-3">{core}</span>
            {settings.autoSelect && !activeGroup && ready && (
              <span className="border-l border-hairline-strong pl-3">Auto</span>
            )}
          </div>
          <RoutePicker />
        </div>
        <div className="flex shrink-0 justify-center @lg:w-[31%]">
          <TunnelGauge
            status={status}
            onClick={toggleConnect}
            disabled={toggling || feedInterrupted || (!connected && (!ready || !coreInfo.installed))}
          />
        </div>
      </div>
      {connection.error && (
        <div role="alert" className="flex items-center gap-3 bg-danger-soft px-5 py-3 text-xs text-danger">
          <p className="max-h-24 flex-1 overflow-auto break-all select-text">{connection.error}</p>
          <Button variant="outline" size="sm" onClick={() => setActiveTab("logs")}>
            View logs
          </Button>
        </div>
      )}
      {!coreInfo.installed && !connected && (
        <div className="flex flex-wrap items-center justify-between gap-2 bg-warning-soft px-5 py-3 text-sm text-warning">
          Install {core} to connect.
          <Button
            size="sm"
            disabled={downloading}
            onClick={async () => {
              setDownloading(true);
              try {
                await downloadCore(settings.coreType);
              } finally {
                setDownloading(false);
              }
            }}
          >
            <Download />
            {downloading ? "Downloading…" : `Download ${core}`}
          </Button>
        </div>
      )}
      <div className="grid items-center gap-4 border-t border-hairline p-4 @xl:grid-cols-[minmax(0,1.55fr)_minmax(0,1fr)] @xl:gap-6 @xl:px-6">
        <ModeSelector />
        <div className="min-w-0 border-t border-hairline pt-3 @xl:border-t-0 @xl:border-l @xl:pt-0 @xl:pl-6">
          <LocalEndpoint />
        </div>
      </div>
    </Card>
  );
}

function TrafficPanel() {
  const stats = useLuminaStats();
  const { settings } = useLumina();
  return (
    <Card className="min-w-0 justify-between gap-3 px-5">
      <div className="flex items-center justify-between gap-2">
        <h2 className="text-[15px] font-bold">Traffic</h2>
        <span className="text-xs text-muted-foreground tabular-nums">
          {formatBytes(stats.totalDown + stats.totalUp)} total
        </span>
      </div>
      <div className="grid grid-cols-2 gap-2">
        {[
          {
            label: "Download",
            icon: ArrowDown,
            tone: "text-download",
            speed: stats.downSpeed,
            total: stats.totalDown,
          },
          { label: "Upload", icon: ArrowUp, tone: "text-upload", speed: stats.upSpeed, total: stats.totalUp },
        ].map(({ label, icon: Icon, tone, speed, total }) => (
          <div key={label} className="tabular-nums">
            <div className={`flex items-center gap-1 text-xs font-semibold ${tone}`}>
              <Icon className="size-3.5" />
              {label}
            </div>
            <div className="mt-0.5 text-lg font-bold tracking-tight @lg:text-xl">{formatSpeed(speed)}</div>
            <div className="text-xs text-muted-foreground">{formatBytes(total)}</div>
          </div>
        ))}
      </div>
      {settings.enableThroughputChart && <ThroughputChart />}
    </Card>
  );
}

function SourcePanel() {
  const {
    activeProfile,
    activeGroup,
    profiles,
    groups,
    setActiveProfile,
    setActiveGroup,
    setActiveTab,
    updateProfileSubscription,
    showToast,
    setAddModalOpen,
  } = useLumina();
  const [busy, setBusy] = useState(false);
  const sources = activeGroup
    ? profiles.filter((p) => activeGroup.group.profileIds.includes(p.id))
    : activeProfile
      ? [activeProfile]
      : [];
  const options = [
    ...profiles.map((p) => ({ value: "profile:" + p.id, label: p.name })),
    ...groups
      .filter((g) => g.group.enabled || g.isActive)
      .map(({ group }) => ({ value: "group:" + group.id, label: `Group · ${group.name}` })),
  ];
  const count = activeGroup?.servers.length ?? activeProfile?.nodes.length ?? 0;
  const perform = async (operation: () => Promise<void>) => {
    if (busy) return;
    setBusy(true);
    try {
      await operation();
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setBusy(false);
    }
  };
  return (
    <Card className="min-w-0 gap-3 px-5">
      <div className="flex items-center justify-between">
        <h2 className="text-[15px] font-bold">{activeGroup ? "Active group" : "Active profile"}</h2>
        {sources.some((p) => p.url) && (
          <Button
            variant="ghost"
            size="icon-xs"
            className="-my-1 text-muted-foreground"
            aria-label="Refresh subscriptions"
            title="Refresh subscriptions"
            disabled={busy}
            onClick={() =>
              perform(async () => {
                for (const p of sources) if (p.url) await updateProfileSubscription(p.id);
              })
            }
          >
            <RefreshCw className={busy ? "animate-spin" : ""} />
          </Button>
        )}
      </div>
      {options.length ? (
        <>
          <SelectField
            value={
              activeGroup
                ? "group:" + activeGroup.group.id
                : activeProfile
                  ? "profile:" + activeProfile.id
                  : ""
            }
            ariaLabel="Active profile or group"
            className="w-full"
            options={options}
            disabled={busy}
            placeholder="Choose a profile"
            onValueChange={(value) =>
              perform(() =>
                value.startsWith("group:")
                  ? setActiveGroup(value.slice(6))
                  : setActiveProfile(value.slice(8)),
              )
            }
          />
          <div className="flex flex-wrap justify-between gap-1 text-xs text-muted-foreground">
            <span>
              {count.toLocaleString()} {count === 1 ? "server" : "servers"}
            </span>
            {activeGroup
              ? activeGroup.group.kind === "select"
                ? "Fixed server"
                : "Automatic recovery"
              : formatRemainingDays(activeProfile?.subscriptionInfo?.expire)}
          </div>
          {activeGroup?.needsReconnect && (
            <p className="text-xs text-warning">Reconnect to use the selected server.</p>
          )}
          {sources.map((p) => {
            const info = p.subscriptionInfo;
            if (!info?.total) return null;
            return (
              <div key={p.id} className="space-y-1.5">
                {activeGroup && (
                  <div className="flex justify-between gap-2 text-xs text-muted-foreground">
                    <span className="truncate">{p.name}</span>
                    <span className="shrink-0">{formatRemainingDays(info.expire)}</span>
                  </div>
                )}
                <UsageMeter
                  used={(info.upload ?? 0) + (info.download ?? 0)}
                  total={info.total}
                  formatBytes={formatBytes}
                />
              </div>
            );
          })}
        </>
      ) : (
        <p className="text-sm leading-relaxed text-muted-foreground">
          Import a subscription URL, paste proxy links or scan a QR code.
        </p>
      )}
      <div className="mt-auto border-t border-hairline pt-2">
        <button
          type="button"
          className="flex h-8 w-full items-center gap-2 text-[13px] font-semibold text-primary-strong hover:underline"
          onClick={() =>
            options.length ? setActiveTab(activeGroup ? "setups" : "profiles") : setAddModalOpen(true)
          }
        >
          <Layers className="size-4" />
          {options.length ? (activeGroup ? "Manage setups" : "Manage profiles") : "Add profile"}
          <ChevronRight className="ml-auto size-4" />
        </button>
      </div>
    </Card>
  );
}

function SetupRow({ setup }: { setup: SetupView }) {
  const { feedInterrupted, testSetupLatency, connectSetup, disconnectSetup, deleteSetup, showToast } =
    useLumina();
  const [measurement, setMeasurement] = useState<LatencyTestResult>();
  const [pinging, setPinging] = useState(false);
  const [changing, setChanging] = useState(false);
  const running = setup.status === "connected";
  const tone = latencyTone(measurement?.latencyMs);
  return (
    <div className="flex flex-wrap items-center justify-between gap-2 px-4 py-3">
      <div className="flex min-w-0 items-center gap-3">
        <Workflow className="size-4 shrink-0 text-muted-foreground" />
        <div className="min-w-0">
          <div className="truncate text-sm font-semibold">{setup.name}</div>
          <div className="truncate text-xs text-muted-foreground">
            Port {setup.mixedPort}
            {setup.activeNodeName && setup.activeNodeName !== setup.name && ` · ${setup.activeNodeName}`}
          </div>
        </div>
      </div>
      <div className="flex flex-wrap items-center gap-2">
        {feedInterrupted ? (
          <span className="text-xs text-warning">Unknown</span>
        ) : (
          <StatusChip status={setup.status} />
        )}
        <Button
          variant="ghost"
          size="sm"
          disabled={pinging || feedInterrupted}
          aria-label={`Test latency of ${setup.name}`}
          title={measurement?.error ?? "Test setup latency"}
          onClick={async () => {
            setPinging(true);
            try {
              const result = await testSetupLatency(setup.id);
              setMeasurement(result);
              if (result.error) showToast(result.error, "error");
            } catch (err) {
              showToast(String(err), "error");
            } finally {
              setPinging(false);
            }
          }}
        >
          <SignalBars latencyMs={measurement?.latencyMs} />
          <span className={tone.colorClass}>
            {pinging ? "…" : measurement?.error ? "Error" : measurement ? tone.label : "Ping"}
          </span>
        </Button>
        <Button
          variant="outline"
          size="sm"
          disabled={
            changing || feedInterrupted || setup.status === "connecting" || setup.status === "disconnecting"
          }
          onClick={async () => {
            setChanging(true);
            try {
              await (running ? disconnectSetup(setup.id) : connectSetup(setup.id));
            } catch {
              /* The store reports setup failures. */
            } finally {
              setChanging(false);
            }
          }}
        >
          {changing ? <LoaderCircle className="animate-spin" /> : <Power />}
          {running ? "Stop" : "Start"}
        </Button>
        <AlertDialog>
          <AlertDialogTrigger asChild>
            <Button
              size="icon-sm"
              variant="ghost"
              aria-label={`Delete ${setup.name}`}
              className="text-muted-foreground hover:text-danger"
            >
              <Trash2 />
            </Button>
          </AlertDialogTrigger>
          <AlertDialogContent>
            <AlertDialogHeader>
              <AlertDialogTitle>Delete {setup.name}?</AlertDialogTitle>
              <AlertDialogDescription>
                This removes the setup and its canvas connections. Any traffic using its listener will stop.
              </AlertDialogDescription>
            </AlertDialogHeader>
            <AlertDialogFooter>
              <AlertDialogCancel>Cancel</AlertDialogCancel>
              <AlertDialogAction
                variant="destructive"
                onClick={() => void deleteSetup(setup.id).catch((err) => showToast(String(err), "error"))}
              >
                Delete setup
              </AlertDialogAction>
            </AlertDialogFooter>
          </AlertDialogContent>
        </AlertDialog>
      </div>
    </div>
  );
}

export function HomePage() {
  const { profiles, defaultSetup, setups, setAddModalOpen } = useLumina();
  const [leakOpen, setLeakOpen] = useState(false);
  const [lanOpen, setLanOpen] = useState(false);
  const others = setups.filter((s) => s.id !== defaultSetup?.id);
  return (
    <div className="flex h-full flex-col">
      <PageHeader
        title="Home"
        className="max-[360px]:[&_button]:px-2"
        actions={
          <>
            <Button
              variant="ghost"
              size="sm"
              onClick={() => setLeakOpen(true)}
              aria-label="Leak test"
              title="Leak test"
            >
              <ShieldCheck />
              <span className="hidden sm:inline">Leak test</span>
            </Button>
            <Button
              variant="outline"
              size="sm"
              onClick={() => setLanOpen(true)}
              aria-label="Share on LAN"
              title="Share on LAN"
            >
              <QrCode />
              <span className="hidden sm:inline">Share on LAN</span>
            </Button>
            {!!profiles.length && (
              <Button size="sm" onClick={() => setAddModalOpen(true)}>
                <Plus />
                Add profile
              </Button>
            )}
          </>
        }
      />
      <PageBody>
        <div className="@container mx-auto w-full max-w-6xl p-4 sm:px-6 sm:py-5">
          <div className="grid grid-cols-1 gap-4">
            <TunnelPanel />
            <div className="grid grid-cols-1 items-start gap-4 @2xl:grid-cols-[minmax(0,1.45fr)_minmax(0,1fr)] @2xl:items-stretch">
              <TrafficPanel />
              <SourcePanel />
            </div>
            {!!others.length && (
              <section
                aria-label="Other setups"
                className="divide-y divide-hairline rounded-xl border border-hairline bg-card"
              >
                {others.map((s) => (
                  <SetupRow key={s.id} setup={s} />
                ))}
              </section>
            )}
          </div>
        </div>
      </PageBody>
      <LeakTestModal open={leakOpen} onOpenChange={setLeakOpen} setupId={defaultSetup?.id} />
      <LanShareModal open={lanOpen} onOpenChange={setLanOpen} setupId={defaultSetup?.id} />
    </div>
  );
}
