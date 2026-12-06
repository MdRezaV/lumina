import { useState } from "react";
import {
  Copy,
  FileCode2,
  Play,
  Plus,
  RefreshCw,
  Shield,
  Square,
  Star,
  Trash2,
  Unlink,
  X,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { ScrollArea } from "@/components/ui/scroll-area";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { Textarea } from "@/components/ui/textarea";
import { api } from "@/lib/tauri";
import { useLumina } from "@/store/useLuminaStore";
import type {
  GraphBranch,
  GraphNodeData,
  GraphRouteRule,
  GroupAutoPolicy,
  GroupKind,
  RegionPreset,
  RuleMatchType,
  SubscriptionSelectionMode,
} from "@/types/lumina";
import type { CanvasFlowNode } from "./layout";

interface NodeInspectorProps {
  node: CanvasFlowNode;
  onUpdateData: (nodeId: string, data: GraphNodeData) => void;
  onDetachFrame: (nodeId: string) => void;
  onDuplicate: (nodeId: string) => void;
  onDelete: (nodeId: string) => void;
  onClose: () => void;
}

export function NodeInspector({
  node,
  onUpdateData,
  onDetachFrame,
  onDuplicate,
  onDelete,
  onClose,
}: NodeInspectorProps) {
  const d = node.data as GraphNodeData;

  return (
    <aside className="flex h-full w-[336px] shrink-0 flex-col border-l border-hairline bg-card text-card-foreground">
      <div className="flex items-center justify-between border-b border-hairline px-4 py-3">
        <div className="min-w-0">
          <div className="text-[11px] font-medium text-muted-foreground">
            {d.kind === "setup"
              ? "Input endpoint"
              : d.kind === "subscription"
                ? "Profile"
                : d.kind === "server"
                  ? "Single config"
                  : d.kind.charAt(0).toUpperCase() + d.kind.slice(1)}
          </div>
          <div className="truncate font-heading text-[15px] font-semibold tracking-tight">
            {node.id}
          </div>
        </div>
        <Button variant="ghost" size="icon-sm" onClick={onClose} aria-label="Close inspector">
          <X className="size-4" />
        </Button>
      </div>

      <ScrollArea className="min-h-0 flex-1">
        <div className="space-y-5 p-4">
          {d.kind === "setup" && (
            <SetupInspector
              data={d}
              onChange={(next) => onUpdateData(node.id, next)}
            />
          )}
          {d.kind === "group" && (
            <GroupInspector
              data={d}
              onChange={(next) => onUpdateData(node.id, next)}
            />
          )}
          {d.kind === "subscription" && (
            <SubscriptionInspector
              data={d}
              onChange={(next) => onUpdateData(node.id, next)}
            />
          )}
          {d.kind === "server" && (
            <ServerInspector
              data={d}
              onChange={(next) => onUpdateData(node.id, next)}
            />
          )}
          {d.kind === "warp" && (
            <WarpInspector
              data={d}
              onChange={(next) => onUpdateData(node.id, next)}
            />
          )}
          {d.kind === "router" && (
            <RouterInspector
              data={d}
              onChange={(next) => onUpdateData(node.id, next)}
            />
          )}
          {d.kind === "frame" && (
            <FrameInspector
              data={d}
              onChange={(next) => onUpdateData(node.id, next)}
            />
          )}

          {node.parentId ? (
            <Button
              variant="outline"
              size="sm"
              className="w-full"
              onClick={() => onDetachFrame(node.id)}
            >
              <Unlink className="mr-1.5 size-3.5" />
              Detach from frame
            </Button>
          ) : null}
        </div>
      </ScrollArea>

      <div className="flex items-center gap-2 border-t border-hairline p-3">
        <Button
          variant="outline"
          size="sm"
          className="flex-1"
          onClick={() => onDuplicate(node.id)}
        >
          <Copy className="mr-1.5 size-3.5" />
          Duplicate
        </Button>
        <Button
          variant="destructive"
          size="sm"
          className="flex-1"
          onClick={() => onDelete(node.id)}
        >
          <Trash2 className="mr-1.5 size-3.5" />
          Delete
        </Button>
      </div>
    </aside>
  );
}

function SetupInspector({
  data,
  onChange,
}: {
  data: Extract<GraphNodeData, { kind: "setup" }>;
  onChange: (next: GraphNodeData) => void;
}) {
  const {
    setups,
    refreshSetups,
    connectSetup,
    disconnectSetup,
    setDefaultSetup,
    showToast,
  } = useLumina();
  const setup = setups.find((s) => s.id === data.setupId);
  const [newName, setNewName] = useState("");
  const [creating, setCreating] = useState(false);
  const [exported, setExported] = useState<string | null>(null);

  const listenHost = data.listenHost ?? setup?.listenHost ?? "127.0.0.1";
  const mixedPort = data.mixedPort ?? setup?.mixedPort ?? 10808;
  const httpPort = data.httpPort ?? setup?.httpPort ?? 10809;

  const handleCreateSetup = async () => {
    if (!newName.trim()) return;
    setCreating(true);
    try {
      const created = await api.createSetup(newName.trim());
      await refreshSetups();
      onChange({
        ...data,
        setupId: created.id,
        label: created.name,
        listenHost: created.listenHost,
        mixedPort: created.mixedPort,
        httpPort: created.httpPort,
      });
      setNewName("");
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setCreating(false);
    }
  };

  const handleExport = async () => {
    if (!setup) return;
    try {
      const json = await api.exportSetupConfig(setup.id);
      setExported(json);
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  return (
    <div className="space-y-4">
      <div className="space-y-1.5">
        <Label>Input endpoint (Setup)</Label>
        <Select
          value={data.setupId}
          onValueChange={(val) => {
            const target = setups.find((s) => s.id === val);
            onChange({
              ...data,
              setupId: val,
              label: target?.name ?? data.label,
              listenHost: target?.listenHost ?? data.listenHost,
              mixedPort: target?.mixedPort ?? data.mixedPort,
              httpPort: target?.httpPort ?? data.httpPort,
            });
          }}
        >
          <SelectTrigger>
            <SelectValue placeholder="Choose an input setup" />
          </SelectTrigger>
          <SelectContent>
            {setups.map((s) => (
              <SelectItem key={s.id} value={s.id}>
                {s.name} ({s.listenHost}:{s.mixedPort})
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </div>

      <div className="space-y-1.5">
        <Label>Input name</Label>
        <Input
          value={data.label ?? setup?.name ?? ""}
          placeholder="Default"
          onChange={(e) =>
            onChange({ ...data, label: e.target.value || null })
          }
        />
      </div>

      <div className="space-y-1.5">
        <div className="flex items-center justify-between">
          <Label>Listen IP</Label>
          <div className="flex gap-1">
            <button
              type="button"
              onClick={() => onChange({ ...data, listenHost: "127.0.0.1" })}
              className="rounded border border-hairline px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground hover:bg-accent hover:text-foreground"
            >
              127.0.0.1
            </button>
            <button
              type="button"
              onClick={() => onChange({ ...data, listenHost: "0.0.0.0" })}
              className="rounded border border-hairline px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground hover:bg-accent hover:text-foreground"
            >
              0.0.0.0
            </button>
          </div>
        </div>
        <Input
          className="font-mono"
          value={listenHost}
          placeholder="127.0.0.1"
          onChange={(e) =>
            onChange({ ...data, listenHost: e.target.value })
          }
        />
      </div>

      <div className="grid grid-cols-2 gap-2">
        <div className="space-y-1.5">
          <Label>SOCKS5 / Mixed port</Label>
          <Input
            type="number"
            min={1}
            max={65535}
            className="font-mono"
            value={mixedPort}
            onChange={(e) => {
              const v = Number(e.target.value);
              onChange({
                ...data,
                mixedPort: Number.isFinite(v) && v > 0 ? v : null,
              });
            }}
          />
        </div>
        <div className="space-y-1.5">
          <Label>HTTP port</Label>
          <Input
            type="number"
            min={1}
            max={65535}
            className="font-mono"
            value={httpPort}
            onChange={(e) => {
              const v = Number(e.target.value);
              onChange({
                ...data,
                httpPort: Number.isFinite(v) && v > 0 ? v : null,
              });
            }}
          />
        </div>
      </div>

      {setup ? (
        <div className="space-y-2 rounded-lg border border-hairline bg-muted/40 p-3 text-xs">
          <div className="flex items-center justify-between">
            <span className="text-muted-foreground">System proxy</span>
            <Button
              size="sm"
              variant={setup.default ? "secondary" : "outline"}
              className="h-7 px-2 text-[11px]"
              disabled={setup.default}
              onClick={() => void setDefaultSetup(setup.id)}
            >
              <Star
                className={`mr-1 size-3 ${setup.default ? "fill-current text-primary-strong" : ""}`}
              />
              {setup.default ? "Default" : "Make default"}
            </Button>
          </div>
          <div className="flex gap-2 pt-1">
            <Button
              size="sm"
              variant={setup.status === "connected" ? "destructive" : "default"}
              className="flex-1"
              onClick={() =>
                setup.status === "connected"
                  ? void disconnectSetup(setup.id)
                  : void connectSetup(setup.id)
              }
            >
              {setup.status === "connected" ? (
                <>
                  <Square className="mr-1.5 size-3 fill-current" />
                  Stop
                </>
              ) : (
                <>
                  <Play className="mr-1.5 size-3 fill-current" />
                  Start
                </>
              )}
            </Button>
            <Button size="sm" variant="outline" onClick={handleExport}>
              <FileCode2 className="mr-1.5 size-3.5" />
              Config
            </Button>
          </div>
        </div>
      ) : null}

      <div className="space-y-1.5 border-t border-hairline pt-3">
        <Label>Or create new input endpoint</Label>
        <div className="flex gap-2">
          <Input
            value={newName}
            placeholder="Input name"
            onChange={(e) => setNewName(e.target.value)}
          />
          <Button
            size="sm"
            variant="outline"
            disabled={creating || !newName.trim()}
            onClick={handleCreateSetup}
          >
            <Plus className="size-3.5" />
          </Button>
        </div>
      </div>

      <Dialog open={exported !== null} onOpenChange={() => setExported(null)}>
        <DialogContent className="max-w-2xl">
          <DialogHeader>
            <DialogTitle>Compiled Core Config</DialogTitle>
          </DialogHeader>
          <pre className="max-h-[60vh] overflow-auto rounded-md border border-hairline bg-muted p-3 font-mono text-[11px]">
            {exported}
          </pre>
        </DialogContent>
      </Dialog>
    </div>
  );
}

function GroupInspector({
  data,
  onChange,
}: {
  data: Extract<GraphNodeData, { kind: "group" }>;
  onChange: (next: GraphNodeData) => void;
}) {
  const {
    groups,
    updateGroup,
    saveGroupPolicy,
    runGroupPolicy,
    selectGroupMember,
    showToast,
  } = useLumina();
  const gv = data.groupId
    ? groups.find((g) => g.group.id === data.groupId)
    : undefined;
  const [running, setRunning] = useState(false);

  const policy: GroupAutoPolicy | undefined = gv?.group.auto;

  const handleKindChange = async (kind: GroupKind) => {
    onChange({ ...data, groupKind: kind });
    if (gv) {
      await updateGroup(gv.group.id, { kind });
    }
  };

  const handlePolicyPatch = async (patch: Partial<GroupAutoPolicy>) => {
    if (!gv || !policy) return;
    await saveGroupPolicy(gv.group.id, { ...policy, ...patch });
  };

  const handleRunTest = async () => {
    if (!gv) return;
    setRunning(true);
    try {
      const msg = await runGroupPolicy(gv.group.id, false);
      showToast(msg, "info");
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setRunning(false);
    }
  };

  return (
    <div className="space-y-4">
      <div className="space-y-1.5">
        <Label>Group name</Label>
        <Input
          value={data.name}
          onChange={(e) => onChange({ ...data, name: e.target.value })}
          onBlur={() => {
            if (gv && data.name.trim() && data.name !== gv.group.name) {
              void updateGroup(gv.group.id, { name: data.name.trim() });
            }
          }}
        />
      </div>

      <div className="space-y-1.5">
        <Label>Selection mode</Label>
        <Select
          value={gv?.group.kind ?? data.groupKind}
          onValueChange={(v) => void handleKindChange(v as GroupKind)}
        >
          <SelectTrigger>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="urlTest">Fastest (URL-test)</SelectItem>
            <SelectItem value="fallback">Fallback</SelectItem>
            <SelectItem value="select">Manual select</SelectItem>
          </SelectContent>
        </Select>
      </div>

      {gv && (gv.group.kind === "select" || data.groupKind === "select") && gv.servers.length > 0 ? (
        <div className="space-y-1.5">
          <Label>Active server</Label>
          <Select
            value={gv.group.activeFingerprint ?? ""}
            onValueChange={(fp) => {
              onChange({ ...data, activeFingerprint: fp });
              void selectGroupMember(gv.group.id, fp);
            }}
          >
            <SelectTrigger>
              <SelectValue placeholder="Pick server" />
            </SelectTrigger>
            <SelectContent>
              {gv.servers.map((s) => (
                <SelectItem key={s.fingerprint} value={s.fingerprint}>
                  {s.name}
                  {s.latencyMs != null ? ` (${s.latencyMs}ms)` : ""}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
      ) : null}

      {gv && policy ? (
        <div className="space-y-3 border-t border-hairline pt-3">
          <div className="flex items-center justify-between">
            <Label>Auto-management</Label>
            <Switch
              checked={policy.enabled}
              onCheckedChange={(enabled) => void handlePolicyPatch({ enabled })}
            />
          </div>

          {policy.enabled ? (
            <div className="grid grid-cols-2 gap-2">
              <div className="space-y-1">
                <Label className="text-[11px]">Test interval (m)</Label>
                <Input
                  type="number"
                  value={policy.testMinutes}
                  onChange={(e) =>
                    void handlePolicyPatch({
                      testMinutes: Math.max(5, Number(e.target.value) || 60),
                    })
                  }
                />
              </div>
              <div className="space-y-1">
                <Label className="text-[11px]">Max latency (ms)</Label>
                <Input
                  type="number"
                  value={policy.maxLatencyMs}
                  onChange={(e) =>
                    void handlePolicyPatch({
                      maxLatencyMs: Math.max(0, Number(e.target.value) || 0),
                    })
                  }
                />
              </div>
            </div>
          ) : null}

          <Button
            size="sm"
            variant="outline"
            className="w-full"
            disabled={running}
            onClick={handleRunTest}
          >
            <RefreshCw
              className={`mr-1.5 size-3.5 ${running ? "animate-spin" : ""}`}
            />
            Run health test now
          </Button>
        </div>
      ) : (
        <p className="text-xs text-muted-foreground">
          Wire Subscriptions, Servers, or child Groups into this block&apos;s{" "}
          <span className="font-mono">members</span> socket.
        </p>
      )}
    </div>
  );
}

function SubscriptionInspector({
  data,
  onChange,
}: {
  data: Extract<GraphNodeData, { kind: "subscription" }>;
  onChange: (next: GraphNodeData) => void;
}) {
  const { profiles } = useLumina();

  return (
    <div className="space-y-4">
      <div className="space-y-1.5">
        <Label>Subscription</Label>
        <Select
          value={data.profileId}
          onValueChange={(val) => onChange({ ...data, profileId: val })}
        >
          <SelectTrigger>
            <SelectValue placeholder="Choose subscription" />
          </SelectTrigger>
          <SelectContent>
            {profiles.map((p) => (
              <SelectItem key={p.id} value={p.id}>
                {p.name} ({p.nodes.length})
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </div>

      <div className="space-y-1.5">
        <Label>When used as traffic hop</Label>
        <Select
          value={data.selectionMode}
          onValueChange={(val) =>
            onChange({
              ...data,
              selectionMode: val as SubscriptionSelectionMode,
            })
          }
        >
          <SelectTrigger>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="auto">Auto (fastest URL-test)</SelectItem>
            <SelectItem value="active">Active server only</SelectItem>
          </SelectContent>
        </Select>
      </div>
    </div>
  );
}

function ServerInspector({
  data,
  onChange,
}: {
  data: Extract<GraphNodeData, { kind: "server" }>;
  onChange: (next: GraphNodeData) => void;
}) {
  const { profiles } = useLumina();
  const [filter, setFilter] = useState("");
  const profile = profiles.find((p) => p.id === data.profileId) ?? profiles[0];
  const nodes = (profile?.nodes ?? []).filter((n) =>
    n.name.toLowerCase().includes(filter.trim().toLowerCase())
  );

  return (
    <div className="space-y-4">
      <div className="space-y-1.5">
        <Label>Subscription</Label>
        <Select
          value={data.profileId}
          onValueChange={(val) => {
            const p = profiles.find((pr) => pr.id === val);
            const first = p?.nodes[0];
            onChange({
              ...data,
              profileId: val,
              fingerprint: first?.id ?? "",
              label: first?.name ?? null,
            });
          }}
        >
          <SelectTrigger>
            <SelectValue placeholder="Choose subscription" />
          </SelectTrigger>
          <SelectContent>
            {profiles.map((p) => (
              <SelectItem key={p.id} value={p.id}>
                {p.name}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </div>

      <div className="space-y-1.5">
        <Label>Server</Label>
        <Input
          placeholder="Filter servers..."
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
        />
        <div className="max-h-56 space-y-1 overflow-y-auto rounded-md border border-hairline p-1.5">
          {nodes.map((n) => {
            const active =
              n.id === data.fingerprint || n.name === data.label;
            return (
              <button
                key={n.id}
                type="button"
                onClick={() =>
                  onChange({
                    ...data,
                    fingerprint: n.id,
                    label: n.name,
                  })
                }
                className={`flex w-full items-center justify-between rounded px-2 py-1.5 text-left text-xs transition-colors ${
                  active
                    ? "bg-primary-soft text-primary-soft-foreground"
                    : "hover:bg-accent"
                }`}
              >
                <span className="truncate">{n.name}</span>
                <span className="ml-2 shrink-0 font-mono text-[10px] text-muted-foreground">
                  {n.latencyMs != null ? `${n.latencyMs}ms` : n.protocol}
                </span>
              </button>
            );
          })}
          {nodes.length === 0 ? (
            <div className="py-3 text-center text-xs text-muted-foreground">
              No matching servers
            </div>
          ) : null}
        </div>
      </div>
    </div>
  );
}

function WarpInspector({
  data,
  onChange,
}: {
  data: Extract<GraphNodeData, { kind: "warp" }>;
  onChange: (next: GraphNodeData) => void;
}) {
  const { settings, registerWarpAccount, showToast } = useLumina();
  const [busy, setBusy] = useState(false);

  const handleRegister = async () => {
    setBusy(true);
    try {
      await registerWarpAccount();
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="space-y-4">
      <div className="rounded-lg border border-hairline bg-muted/40 p-3 text-xs">
        {settings.warpConfig ? (
          <div className="space-y-1">
            <div className="font-medium text-success">WARP account ready</div>
            <div className="font-mono text-[11px] text-muted-foreground">
              {settings.warpConfig.addressV4}
            </div>
          </div>
        ) : (
          <div className="space-y-2">
            <div className="text-muted-foreground">
              No WARP credentials registered yet.
            </div>
            <Button
              size="sm"
              className="w-full"
              disabled={busy}
              onClick={handleRegister}
            >
              <Shield className="mr-1.5 size-3.5" />
              {busy ? "Registering..." : "Register free WARP account"}
            </Button>
          </div>
        )}
      </div>

      <div className="space-y-1.5">
        <Label>Block label</Label>
        <Input
          value={data.label ?? ""}
          placeholder="Cloudflare WARP"
          onChange={(e) =>
            onChange({ ...data, label: e.target.value || null })
          }
        />
      </div>

      <div className="grid grid-cols-2 gap-2">
        <div className="space-y-1.5">
          <Label>Endpoint host</Label>
          <Input
            value={data.endpointHost ?? ""}
            placeholder={settings.warpConfig?.endpointHost ?? "162.159.192.1"}
            onChange={(e) =>
              onChange({ ...data, endpointHost: e.target.value || null })
            }
          />
        </div>
        <div className="space-y-1.5">
          <Label>Port</Label>
          <Input
            type="number"
            value={data.endpointPort ?? ""}
            placeholder={String(settings.warpConfig?.endpointPort ?? 2408)}
            onChange={(e) =>
              onChange({
                ...data,
                endpointPort: e.target.value ? Number(e.target.value) : null,
              })
            }
          />
        </div>
      </div>
    </div>
  );
}

function RouterInspector({
  data,
  onChange,
}: {
  data: Extract<GraphNodeData, { kind: "router" }>;
  onChange: (next: GraphNodeData) => void;
}) {
  const [branchLabel, setBranchLabel] = useState("");
  const [ruleValue, setRuleValue] = useState("");
  const [ruleMatchType, setRuleMatchType] =
    useState<RuleMatchType>("domainSuffix");
  const [ruleTarget, setRuleTarget] = useState("direct");

  const addBranch = () => {
    if (!branchLabel.trim()) return;
    const id = `b-${Date.now().toString(36)}`;
    const nextBranches: GraphBranch[] = [
      ...(data.branches ?? []),
      { id, label: branchLabel.trim() },
    ];
    onChange({ ...data, branches: nextBranches });
    setBranchLabel("");
  };

  const removeBranch = (id: string) => {
    onChange({
      ...data,
      branches: (data.branches ?? []).filter((b) => b.id !== id),
      rules: data.rules.map((r) =>
        r.target === id ? { ...r, target: "proxy" } : r
      ),
    });
  };

  const addRule = () => {
    if (!ruleValue.trim()) return;
    const rule: GraphRouteRule = {
      id: `r-${Date.now().toString(36)}`,
      enabled: true,
      matchType: ruleMatchType,
      value: ruleValue.trim(),
      target: ruleTarget,
    };
    onChange({ ...data, rules: [...data.rules, rule] });
    setRuleValue("");
  };

  return (
    <div className="space-y-4">
      <div className="space-y-1.5">
        <Label>Region preset</Label>
        <Select
          value={data.regionPreset}
          onValueChange={(v) =>
            onChange({ ...data, regionPreset: v as RegionPreset })
          }
        >
          <SelectTrigger>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="bypassLan">Bypass LAN</SelectItem>
            <SelectItem value="iran">Iran</SelectItem>
            <SelectItem value="china">China</SelectItem>
            <SelectItem value="russia">Russia</SelectItem>
            <SelectItem value="global">Global</SelectItem>
          </SelectContent>
        </Select>
      </div>

      <div className="flex items-center justify-between">
        <Label>Bypass private LAN IPs</Label>
        <Switch
          checked={data.bypassLan}
          onCheckedChange={(bypassLan) => onChange({ ...data, bypassLan })}
        />
      </div>

      <div className="space-y-2 border-t border-hairline pt-3">
        <Label>Split output branches</Label>
        <div className="flex gap-1.5">
          <Input
            value={branchLabel}
            placeholder="e.g. AI / Streaming"
            onChange={(e) => setBranchLabel(e.target.value)}
          />
          <Button size="sm" variant="outline" onClick={addBranch}>
            <Plus className="size-3.5" />
          </Button>
        </div>
        {(data.branches ?? []).map((b) => (
          <div
            key={b.id}
            className="flex items-center justify-between rounded border border-hairline px-2 py-1 text-xs"
          >
            <span className="truncate">{b.label}</span>
            <Button
              size="icon"
              variant="ghost"
              className="size-6"
              onClick={() => removeBranch(b.id)}
            >
              <X className="size-3" />
            </Button>
          </div>
        ))}
      </div>

      <div className="space-y-2 border-t border-hairline pt-3">
        <Label>Routing rules</Label>
        <div className="space-y-1.5">
          <div className="grid grid-cols-2 gap-1.5">
            <Select
              value={ruleMatchType}
              onValueChange={(v) => setRuleMatchType(v as RuleMatchType)}
            >
              <SelectTrigger className="h-8 text-xs">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="domainSuffix">Domain suffix</SelectItem>
                <SelectItem value="domain">Domain</SelectItem>
                <SelectItem value="domainKeyword">Keyword</SelectItem>
                <SelectItem value="ipCidr">IP CIDR</SelectItem>
                <SelectItem value="port">Port</SelectItem>
              </SelectContent>
            </Select>
            <Select value={ruleTarget} onValueChange={setRuleTarget}>
              <SelectTrigger className="h-8 text-xs">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="direct">Direct</SelectItem>
                <SelectItem value="block">Block</SelectItem>
                <SelectItem value="proxy">Default</SelectItem>
                {(data.branches ?? []).map((b) => (
                  <SelectItem key={b.id} value={b.id}>
                    {b.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
          <div className="flex gap-1.5">
            <Input
              className="h-8 text-xs"
              placeholder="openai.com"
              value={ruleValue}
              onChange={(e) => setRuleValue(e.target.value)}
            />
            <Button size="sm" variant="outline" onClick={addRule}>
              Add
            </Button>
          </div>
        </div>

        <div className="space-y-1">
          {data.rules.map((r) => (
            <div
              key={r.id}
              className="flex items-center justify-between gap-2 rounded border border-hairline px-2 py-1 text-xs"
            >
              <div className="min-w-0 flex-1">
                <div className="truncate font-mono text-[11px]">{r.value}</div>
                <div className="text-[10px] text-muted-foreground">
                  {r.matchType} → {r.target}
                </div>
              </div>
              <Button
                size="icon"
                variant="ghost"
                className="size-6 shrink-0"
                onClick={() =>
                  onChange({
                    ...data,
                    rules: data.rules.filter((item) => item.id !== r.id),
                  })
                }
              >
                <Trash2 className="size-3" />
              </Button>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

function FrameInspector({
  data,
  onChange,
}: {
  data: Extract<GraphNodeData, { kind: "frame" }>;
  onChange: (next: GraphNodeData) => void;
}) {
  return (
    <div className="space-y-4">
      <div className="space-y-1.5">
        <Label>Frame title</Label>
        <Input
          value={data.label}
          onChange={(e) => onChange({ ...data, label: e.target.value })}
        />
      </div>
      <div className="space-y-1.5">
        <Label>Note</Label>
        <Textarea
          rows={3}
          value={data.note ?? ""}
          placeholder="Optional note..."
          onChange={(e) =>
            onChange({ ...data, note: e.target.value || null })
          }
        />
      </div>
      <div className="space-y-1.5">
        <Label>Tone</Label>
        <Select
          value={data.tone ?? "default"}
          onValueChange={(v) =>
            onChange({ ...data, tone: v === "default" ? null : v })
          }
        >
          <SelectTrigger>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="default">Neutral</SelectItem>
            <SelectItem value="primary">Accent</SelectItem>
            <SelectItem value="success">Success</SelectItem>
            <SelectItem value="warning">Warning</SelectItem>
          </SelectContent>
        </Select>
      </div>
    </div>
  );
}
