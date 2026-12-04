import { useEffect, useMemo, useState } from "react"
import {
  Activity,
  Check,
  ChevronDown,
  Gauge,
  Layers,
  Loader2,
  Play,
  Plus,
  Power,
  Search,
  Trash2,
  Zap,
} from "lucide-react"
import { PageBody, PageHeader } from "../components/PageHeader"
import { ProtocolBadge } from "../components/ProtocolBadge"
import { SignalBars } from "../components/SignalBars"
import { SpeedTestModal } from "../components/SpeedTestModal"
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog"
import { Button } from "@/components/ui/button"
import { Card, CardContent } from "@/components/ui/card"
import { Checkbox } from "@/components/ui/checkbox"
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@/components/ui/empty"
import { Field, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
} from "@/components/ui/input-group"
import { SelectField } from "@/components/SelectField"
import { Switch } from "@/components/ui/switch";
import { formatBytes, latencyTone } from "../lib/format";
import { useLumina } from "../store/useLuminaStore";
import type {
  GroupAutoPolicy,
  GroupKind,
  GroupServer,
  GroupView,
  Profile,
} from "../types/lumina";

const KIND_OPTIONS: { value: GroupKind; label: string; hint: string }[] = [
  {
    value: "urlTest",
    label: "Auto best",
    hint:
      "The best server of the group carries the traffic. Lumina points the group at it after every test, without interrupting the tunnel.",
  },
  {
    value: "select",
    label: "Select",
    hint: "You pick the active server of the group by hand.",
  },
  {
    value: "fallback",
    label: "Fallback",
    hint:
      "The current server stays as long as it works. When it fails, the next best one takes over.",
  },
];

function kindLabel(kind: GroupKind): string {
  return KIND_OPTIONS.find((o) => o.value === kind)?.label ?? "Auto best";
}

function formatRunTime(value?: string | null): string {
  if (!value) return "";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleString();
}

/**
 * The whole policy as one sentence, so the settings can be read instead of
 * decoded. It names what runs, how often, what it drops and what it keeps.
 */
function policySummary(policy: GroupAutoPolicy): string {
  if (!policy.enabled) {
    return "Auto-management is off. The group keeps the servers it has and never changes them by itself.";
  }

  const parts: string[] = [];

  if (policy.updateHours > 0) {
    parts.push(
      `The subscriptions are refreshed every ${policy.updateHours} hour${
        policy.updateHours === 1 ? "" : "s"
      }.`,
    );
  }

  const pingScope =
    policy.testLimit > 0
      ? `${policy.testLimit} of the servers`
      : "every server";
  parts.push(
    `Every ${policy.testMinutes} minute${
      policy.testMinutes === 1 ? "" : "s"
    } the group pings ${pingScope}${
      policy.testRandom ? " at random" : ""
    }.`,
  );

  if (policy.maxLatencyMs > 0) {
    parts.push(`Servers slower than ${policy.maxLatencyMs} ms are dropped.`);
  }
  if (policy.maxMembers > 0) {
    parts.push(`Only the ${policy.maxMembers} fastest stay in the group.`);
  }

  if (policy.speedTestEnabled) {
    parts.push(
      `Every ${policy.speedTestIntervalHours} hour${
        policy.speedTestIntervalHours === 1 ? "" : "s"
      }, ${policy.speedTestLimit} server${
        policy.speedTestLimit === 1 ? "" : "s"
      } get a speed test of ${policy.speedTestSizeMb} MB each.`,
    );
  }

  parts.push(
    policy.pick === "speed" && policy.speedTestEnabled
      ? "The tunnel follows the fastest download."
      : "The tunnel follows the fastest answer.",
  );

  return parts.join(" ");
}

export function GroupsPage() {
  const {
    groups,
    profiles,
    connection,
    settings,
    speedTestProgress,
    createGroup,
    deleteGroup,
    updateGroup,
    setGroupProfiles,
    selectGroupMember,
    setActiveGroup,
    saveGroupPolicy,
    runGroupPolicy,
    startGroupSpeedTest,
    showToast,
  } = useLumina();

  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [newName, setNewName] = useState("");
  const [newKind, setNewKind] = useState<GroupKind>("urlTest");
  const [newProfiles, setNewProfiles] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [pendingDelete, setPendingDelete] = useState<GroupView | null>(null);

  const selected = useMemo(
    () => groups.find((g) => g.group.id === selectedId) ?? null,
    [groups, selectedId],
  );

  useEffect(() => {
    if (selectedId && !groups.some((g) => g.group.id === selectedId)) {
      setSelectedId(null);
    }
  }, [groups, selectedId]);

  const handleCreate = async () => {
    const name = newName.trim();
    if (!name) return;
    setBusy(true);
    try {
      await createGroup(name, newKind, newProfiles);
      setNewName("");
      setNewProfiles([]);
      setCreating(false);
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setBusy(false);
    }
  };

  const handleUse = async (view: GroupView) => {
    try {
      await setActiveGroup(view.isActive ? null : view.group.id);
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const handleConfirmDelete = async () => {
    if (!pendingDelete) return;
    const target = pendingDelete;
    setPendingDelete(null);
    try {
      await deleteGroup(target.group.id);
      setSelectedId(null);
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  if (selected) {
    return (
      <GroupDetail
        key={selected.group.id}
        view={selected}
        profiles={profiles}
        connected={connection.status === "connected"}
        speedTestProgress={speedTestProgress}
        settings={settings}
        onBack={() => setSelectedId(null)}
        onDelete={() => setPendingDelete(selected)}
        onRename={(name) => updateGroup(selected.group.id, { name })}
        onKind={(kind) => updateGroup(selected.group.id, { kind })}
        onUse={() => handleUse(selected)}
        onToggleProfile={(profileId) => {
          const current = selected.group.profileIds;
          const next = current.includes(profileId)
            ? current.filter((id) => id !== profileId)
            : [...current, profileId];
          setGroupProfiles(selected.group.id, next);
        }}
        onSelectServer={(fingerprint) =>
          selectGroupMember(selected.group.id, fingerprint)
        }
        onSavePolicy={(policy) => saveGroupPolicy(selected.group.id, policy)}
        onRun={async () => {
          try {
            await runGroupPolicy(selected.group.id, true);
          } catch (err) {
            showToast(String(err), "error");
          }
        }}
        onSpeedTest={async (direction, sizeMb, limit) => {
          try {
            await startGroupSpeedTest(selected.group.id, direction, sizeMb, limit);
          } catch (err) {
            showToast(String(err), "error");
          }
        }}
        pendingDelete={pendingDelete}
        onPendingDeleteChange={setPendingDelete}
        onConfirmDelete={handleConfirmDelete}
      />
    );
  }

  return (
    <div className="flex h-full flex-col">
      <PageHeader
        title="Groups"
        description="Bundle the servers of several subscriptions into one place, and let Lumina keep it healthy or let you choose by hand."
        actions={
          <Button
            type="button"
            onClick={() => setCreating((prev) => !prev)}
            aria-expanded={creating}
          >
            <Plus data-icon="inline-start" />
            New group
          </Button>
        }
      />

      <PageBody>
        <div className="mx-auto w-full max-w-5xl px-4 py-5 sm:px-6">
          {creating && (
            <Card className="mb-5 gap-0 py-0 shadow-none">
              <CardContent className="flex flex-col gap-4 p-5">
                <div>
                  <h2 className="font-heading text-sm font-semibold">
                    New group
                  </h2>
                  <p className="mt-0.5 text-[13px] text-muted-foreground">
                    Give it a name, choose how it picks its server, and pick the
                    subscriptions it takes its servers from.
                  </p>
                </div>

                <div className="flex flex-wrap items-end gap-3">
                  <Field className="min-w-[220px] flex-1">
                    <FieldLabel htmlFor="new-group-name">Name</FieldLabel>
                    <Input
                      id="new-group-name"
                      type="text"
                      value={newName}
                      autoFocus
                      maxLength={80}
                      onChange={(e) => setNewName(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") handleCreate();
                      }}
                      placeholder="My group"
                    />
                  </Field>
                  <Field className="w-full sm:w-48">
                    <FieldLabel htmlFor="new-group-kind">Type</FieldLabel>
                    <SelectField
                      value={newKind}
                      onValueChange={(v) => setNewKind(v)}
                      options={KIND_OPTIONS.map((o) => ({
                        value: o.value,
                        label: o.label,
                      }))}
                      id="new-group-kind"
                      className="w-full"
                    />
                  </Field>
                </div>
                <p className="-mt-2 text-[12px] text-muted-foreground">
                  {KIND_OPTIONS.find((o) => o.value === newKind)?.hint}
                </p>

                <SubscriptionList
                  profiles={profiles}
                  selected={newProfiles}
                  onToggle={(id) =>
                    setNewProfiles((prev) =>
                      prev.includes(id)
                        ? prev.filter((p) => p !== id)
                        : [...prev, id],
                    )
                  }
                />

                <div className="flex items-center gap-2">
                  <Button
                    type="button"
                    onClick={handleCreate}
                    disabled={busy || !newName.trim()}
                  >
                    {busy && <Loader2 className="animate-spin" data-icon="inline-start" />}
                    Create group
                  </Button>
                  <Button
                    type="button"
                    variant="outline"
                    onClick={() => setCreating(false)}
                  >
                    Cancel
                  </Button>
                </div>
              </CardContent>
            </Card>
          )}

          {groups.length === 0 && !creating ? (
            <Empty className="mx-auto max-w-md">
              <EmptyHeader>
                <EmptyMedia variant="icon">
                  <Layers aria-hidden="true" />
                </EmptyMedia>
                <EmptyTitle>No groups yet</EmptyTitle>
                <EmptyDescription>
                  A group bundles the servers of your subscriptions into one
                  place, so you can switch between them or let Lumina pick the
                  fastest.
                </EmptyDescription>
              </EmptyHeader>
              <EmptyContent>
                <Button type="button" onClick={() => setCreating(true)}>
                  <Plus data-icon="inline-start" />
                  Create your first group
                </Button>
              </EmptyContent>
            </Empty>
          ) : (
            <div className="grid grid-cols-1 items-start gap-3 lg:grid-cols-2">
              {groups.map((view) => (
                <GroupCard
                  key={view.group.id}
                  view={view}
                  profiles={profiles}
                  onOpen={() => setSelectedId(view.group.id)}
                  onUse={() => handleUse(view)}
                />
              ))}
            </div>
          )}
        </div>
      </PageBody>
    </div>
  );
}

function GroupCard({
  view,
  profiles,
  onOpen,
  onUse,
}: {
  view: GroupView;
  profiles: Profile[];
  onOpen: () => void;
  onUse: () => void;
}) {
  const group = view.group;
  const subscriptions = group.profileIds
    .map((id) => profiles.find((p) => p.id === id))
    .filter((p): p is Profile => Boolean(p));
  const activeServers = view.servers.filter((s) => s.inGroup).length;

  return (
    <Card className="gap-0 py-0 shadow-none">
      <CardContent className="flex flex-col gap-3 p-4">
        <div className="flex items-start justify-between gap-3">
          <button
            type="button"
            onClick={onOpen}
            className="min-w-0 flex-1 text-left"
          >
            <div className="flex flex-wrap items-center gap-2">
              <span className="truncate text-[15px] font-medium">{group.name}</span>
              <span className="rounded-[5px] bg-muted px-1.5 py-0.5 text-[10px] font-medium text-muted-foreground">
                {kindLabel(group.kind)}
              </span>
              {group.kind !== "select" && (
                <span className="rounded-[5px] bg-muted px-1.5 py-0.5 text-[10px] text-muted-foreground">
                  {group.auto.pick === "speed"
                    ? "fastest download"
                    : "fastest answer"}
                </span>
              )}
              {view.isActive && (
                <span className="rounded-[5px] bg-success-soft px-1.5 py-0.5 text-[10px] font-medium text-success">
                  in use
                </span>
              )}
              {group.auto.enabled && (
                <span className="rounded-[5px] bg-muted px-1.5 py-0.5 text-[10px] text-muted-foreground">
                  auto
                </span>
              )}
            </div>
            <div className="mt-1 text-[12px] text-muted-foreground">
              {subscriptions.length === 0
                ? "No subscription picked yet"
                : `${subscriptions.length} subscription${
                    subscriptions.length === 1 ? "" : "s"
                  } · ${activeServers}/${view.servers.length} server${
                    activeServers === 1 ? "" : "s"
                  } in use`}
            </div>
          </button>

          <Button
            type="button"
            size="sm"
            variant={view.isActive ? "outline" : "default"}
            onClick={onUse}
            disabled={!view.isActive && view.servers.length === 0}
            className="shrink-0"
          >
            {view.isActive ? (
              <Power data-icon="inline-start" />
            ) : (
              <Play data-icon="inline-start" />
            )}
            {view.isActive ? "Stop using" : "Use group"}
          </Button>
        </div>

        {subscriptions.length > 0 && (
          <div className="flex flex-wrap gap-1.5">
            {subscriptions.map((profile) => (
              <span
                key={profile.id}
                className="rounded-md bg-muted px-2 py-0.5 text-[11px] text-muted-foreground"
              >
                {profile.name}
              </span>
            ))}
          </div>
        )}

        {(group.lastSummary ||
          (group.auto.speedTestEnabled && group.lastSpeedTestAt)) && (
          <div className="flex flex-col gap-0.5 text-[11px] text-muted-foreground">
            {group.lastSummary && <div className="truncate">{group.lastSummary}</div>}
            {group.auto.speedTestEnabled && group.lastSpeedTestAt && (
              <div className="truncate">
                Speed test {formatRunTime(group.lastSpeedTestAt)}
              </div>
            )}
          </div>
        )}
      </CardContent>
    </Card>
  );
}

function SubscriptionList({
  profiles,
  selected,
  onToggle,
}: {
  profiles: Profile[];
  selected: string[];
  onToggle: (profileId: string) => void;
}) {
  const [open, setOpen] = useState<string | null>(null);

  if (profiles.length === 0) {
    return (
      <p className="py-2 text-[13px] text-muted-foreground">
        You have no subscription yet. Add one in Profiles first.
      </p>
    );
  }

  return (
    <div className="overflow-hidden rounded-xl border border-hairline divide-y divide-hairline">
      {profiles.map((profile) => {
        const isPicked = selected.includes(profile.id);
        const isOpen = open === profile.id;
        const info = profile.subscriptionInfo;
        const used = (info?.upload ?? 0) + (info?.download ?? 0);
        const total = info?.total ?? 0;
        const usagePct = total > 0 ? Math.min(100, (used / total) * 100) : 0;
        const countries = countCountries(profile);

        return (
          <div key={profile.id} className="bg-canvas">
            <div className="flex items-center gap-3 px-3.5 py-2.5">
              <label className="flex min-w-0 flex-1 cursor-pointer items-center gap-3">
                <Checkbox
                  checked={isPicked}
                  onCheckedChange={() => onToggle(profile.id)}
                  aria-label={`Use the subscription ${profile.name}`}
                />
                <span className="min-w-0">
                  <span className="flex min-w-0 items-center gap-2">
                    <span className="truncate text-[13px] font-medium">
                      {profile.name}
                    </span>
                    {isPicked && (
                      <span className="shrink-0 rounded-[5px] bg-success-soft px-1.5 py-0.5 text-[10px] font-medium text-success">
                        in the group
                      </span>
                    )}
                  </span>
                  <span className="block truncate text-[11px] text-muted-foreground">
                    {profile.nodes.length} server
                    {profile.nodes.length === 1 ? "" : "s"}
                    {info?.total ? ` · ${formatBytes(used)} of ${formatBytes(total)}` : ""}
                    {` · updated ${relativeTime(profile.lastUpdated)}`}
                  </span>
                </span>
              </label>

              <button
                type="button"
                onClick={() => setOpen(isOpen ? null : profile.id)}
                aria-expanded={isOpen}
                className="flex h-8 shrink-0 items-center gap-1 rounded-lg px-2 text-[11px] text-muted-foreground transition-colors hover:text-foreground"
              >
                Details
                <ChevronDown
                  className={`size-3.5 transition-transform duration-150 ${
                    isOpen ? "rotate-180" : ""
                  }`}
                  strokeWidth={1.6}
                  aria-hidden="true"
                />
              </button>
            </div>

            {isOpen && (
              <div className="flex flex-col gap-3 px-3.5 pb-3.5 pt-1">
                {total > 0 && (
                  <div className="flex flex-col gap-1.5">
                    <div className="h-1 w-full overflow-hidden rounded-full bg-muted">
                      <div
                        className="h-full rounded-full bg-primary"
                        style={{ width: `${usagePct}%` }}
                      />
                    </div>
                    <div className="flex justify-between text-[11px] tabular-nums text-muted-foreground">
                      <span>
                        {formatBytes(used)} used ({usagePct.toFixed(0)}%)
                      </span>
                      <span>{formatBytes(total)} total</span>
                    </div>
                  </div>
                )}

                <div className="grid grid-cols-2 gap-x-4 gap-y-2 text-[11px] sm:grid-cols-3">
                  <Detail label="Servers" value={String(profile.nodes.length)} />
                  <Detail
                    label="Last update"
                    value={relativeTime(profile.lastUpdated)}
                  />
                  <Detail
                    label="Updates every"
                    value={
                      profile.autoUpdateHours > 0
                        ? `${profile.autoUpdateHours} h`
                        : "manual"
                    }
                  />
                  {info?.expire ? (
                    <Detail
                      label="Valid until"
                      value={new Date(info.expire * 1000).toLocaleDateString()}
                    />
                  ) : null}
                  {info?.total ? (
                    <Detail label="Data left" value={formatBytes(total - used)} />
                  ) : null}
                  {profile.url ? (
                    <Detail
                      label="Address"
                      value={profile.url}
                      mono
                      truncate
                    />
                  ) : null}
                </div>

                {countries.length > 0 && (
                  <div className="flex flex-col gap-1.5">
                    <span className="text-[11px] text-muted-foreground">
                      Where the servers are
                    </span>
                    <div className="flex flex-wrap gap-1.5">
                      {countries.map(([code, count]) => (
                        <span
                          key={code}
                          className="rounded-md bg-muted px-2 py-0.5 font-mono text-[11px] tabular-nums text-muted-foreground"
                        >
                          {code} · {count}
                        </span>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
}

function Detail({
  label,
  value,
  mono,
  truncate,
}: {
  label: string;
  value: string;
  mono?: boolean;
  truncate?: boolean;
}) {
  return (
    <div className="min-w-0">
      <div className="text-muted-foreground">{label}</div>
      <div
        className={`text-foreground/80 ${mono ? "font-mono" : ""} ${
          truncate ? "truncate" : ""
        }`}
        title={value}
      >
        {value}
      </div>
    </div>
  );
}

function countCountries(profile: Profile): [string, number][] {
  const counts = new Map<string, number>();
  for (const node of profile.nodes) {
    if (!node.countryCode) continue;
    counts.set(node.countryCode, (counts.get(node.countryCode) ?? 0) + 1);
  }
  return Array.from(counts.entries()).sort((a, b) => b[1] - a[1]).slice(0, 8);
}

function relativeTime(value?: string | null): string {
  if (!value) return "never";
  const time = new Date(value).getTime();
  if (Number.isNaN(time)) return "never";
  const minutes = Math.round((Date.now() - time) / 60000);
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.round(minutes / 60);
  if (hours < 24) return `${hours} h ago`;
  const days = Math.round(hours / 24);
  return `${days} d ago`;
}

interface GroupDetailProps {
  view: GroupView;
  profiles: Profile[];
  connected: boolean;
  speedTestProgress: { groupId?: string | null; running: boolean } | null;
  settings: {
    coreType: string;
    speedTestDirection: string;
    speedTestSizeMb: number;
    speedTestLimit: number;
  };
  onBack: () => void;
  onDelete: () => void;
  onRename: (name: string) => void;
  onKind: (kind: GroupKind) => void;
  onUse: () => void;
  onToggleProfile: (profileId: string) => void;
  onSelectServer: (fingerprint: string) => void;
  onSavePolicy: (policy: GroupAutoPolicy) => void;
  onRun: () => Promise<void>;
  onSpeedTest: (
    direction: "download" | "upload" | "both",
    sizeMb: number,
    limit: number,
  ) => Promise<void>;
  pendingDelete: GroupView | null;
  onPendingDeleteChange: (view: GroupView | null) => void;
  onConfirmDelete: () => Promise<void>;
}

function GroupDetail({
  view,
  profiles,
  connected,
  speedTestProgress,
  settings,
  onBack,
  onDelete,
  onRename,
  onKind,
  onUse,
  onToggleProfile,
  onSelectServer,
  onSavePolicy,
  onRun,
  onSpeedTest,
  pendingDelete,
  onPendingDeleteChange,
  onConfirmDelete,
}: GroupDetailProps) {
  const group = view.group;
  const [name, setName] = useState(group.name);
  const [policy, setPolicy] = useState<GroupAutoPolicy>(group.auto);
  const [query, setQuery] = useState("");
  const [running, setRunning] = useState(false);
  const [speedOpen, setSpeedOpen] = useState(false);

  const servers = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return view.servers;
    return view.servers.filter(
      (s) =>
        s.name.toLowerCase().includes(needle) ||
        s.server.toLowerCase().includes(needle) ||
        s.protocol.toLowerCase().includes(needle),
    );
  }, [view.servers, query]);

  const inUse = view.servers.filter((s) => s.inGroup);
  const isSpeedRunning =
    speedTestProgress?.running === true && speedTestProgress.groupId === group.id;

  const handleRun = async () => {
    setRunning(true);
    try {
      await onRun();
    } finally {
      setRunning(false);
    }
  };

  return (
    <div className="flex h-full flex-col">
      <PageHeader
        title={group.name}
        onBack={onBack}
        backLabel="All groups"
        description={`${kindLabel(group.kind)} · ${inUse.length} of ${
          view.servers.length
        } servers carry the traffic`}
        actions={
          <>
            <Button
              type="button"
              variant={view.isActive ? "outline" : "default"}
              onClick={onUse}
              disabled={!view.isActive && view.servers.length === 0}
            >
              {view.isActive ? (
                <Power data-icon="inline-start" />
              ) : (
                <Play data-icon="inline-start" />
              )}
              {view.isActive ? "Stop using" : "Use group"}
            </Button>
            <Button
              type="button"
              variant="outline"
              onClick={() => setSpeedOpen(true)}
              disabled={inUse.length === 0}
            >
              <Gauge data-icon="inline-start" />
              Speed test
            </Button>
            <Button
              type="button"
              variant="ghost"
              size="icon"
              aria-label="Delete group"
              onClick={onDelete}
              className="text-muted-foreground hover:text-danger"
            >
              <Trash2 aria-hidden="true" />
            </Button>
          </>
        }
      />

      <PageBody>
        <div className="mx-auto flex w-full max-w-4xl flex-col gap-5 px-4 py-5 sm:px-6">
          {view.needsReconnect && (
            <div className="rounded-xl border border-warning/35 bg-warning-soft px-4 py-3 text-[13px] text-warning">
              The server this group points at is not in the running
              configuration yet. Reconnect to use it.
            </div>
          )}

          {/* ------------------------------------------- settings row */}
          <Card className="gap-0 py-0 shadow-none">
            <CardContent className="grid grid-cols-1 gap-4 p-4 sm:grid-cols-[minmax(0,1fr)_200px]">
              <Field>
                <FieldLabel htmlFor="group-name">Name</FieldLabel>
                <Input
                  id="group-name"
                  type="text"
                  value={name}
                  maxLength={80}
                  onChange={(e) => setName(e.target.value)}
                  onBlur={() => {
                    if (name.trim() && name !== group.name) onRename(name.trim());
                  }}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && name.trim() && name !== group.name) {
                      onRename(name.trim());
                    }
                  }}
                />
              </Field>
              <Field>
                <FieldLabel htmlFor="group-kind">Type</FieldLabel>
                <SelectField
                  value={group.kind}
                  onValueChange={(kind) => onKind(kind)}
                  options={KIND_OPTIONS.map((o) => ({
                    value: o.value,
                    label: o.label,
                  }))}
                  id="group-kind"
                  className="w-full"
                />
                <p className="text-[11px] leading-snug text-muted-foreground">
                  {KIND_OPTIONS.find((o) => o.value === group.kind)?.hint}
                </p>
              </Field>
            </CardContent>
          </Card>

          {/* ------------------------------------------ subscriptions */}
          <Card className="gap-0 py-0 shadow-none">
            <CardContent className="flex flex-col gap-4 p-4 sm:p-5">
              <div className="flex flex-wrap items-start justify-between gap-3">
                <div>
                  <h2 className="font-heading text-sm font-semibold">
                    Subscriptions
                  </h2>
                  <p className="mt-0.5 text-[13px] text-muted-foreground">
                    The servers of these subscriptions are the servers of the
                    group. Pick more than one to mix them.
                  </p>
                </div>
                <span className="shrink-0 font-mono text-[11px] tabular-nums text-muted-foreground">
                  {group.profileIds.length} of {profiles.length} picked
                </span>
              </div>

              <SubscriptionList
                profiles={profiles}
                selected={group.profileIds}
                onToggle={onToggleProfile}
              />
            </CardContent>
          </Card>

          {/* --------------------------------------- auto management */}
          <Card className="gap-0 py-0 shadow-none">
            <CardContent className="flex flex-col gap-5 p-4 sm:p-5">
              <div className="flex flex-wrap items-start justify-between gap-3">
                <div className="min-w-0">
                  <h2 className="font-heading text-sm font-semibold">
                    Auto-management
                  </h2>
                  <p className="mt-0.5 max-w-lg text-[13px] text-muted-foreground">
                    Lumina refreshes the subscriptions, pings the servers and
                    keeps only the healthy ones. It then points the tunnel at
                    the best of them.
                  </p>
                </div>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  onClick={handleRun}
                  disabled={running || !policy.enabled}
                  title={
                    policy.enabled
                      ? "Refresh the subscriptions, ping every server, then rebuild the group"
                      : "Turn auto-management on first"
                  }
                  className="shrink-0"
                >
                  {running ? (
                    <Loader2 className="animate-spin" data-icon="inline-start" />
                  ) : (
                    <Activity data-icon="inline-start" />
                  )}
                  Test now
                </Button>
              </div>

              <div className="flex items-center justify-between gap-4 rounded-xl border border-hairline bg-field px-3.5 py-3">
                <div className="min-w-0">
                  <div className="text-[13px] font-medium">
                    Keep this group healthy on its own
                  </div>
                  <p className="mt-0.5 text-[11px] leading-snug text-muted-foreground">
                    Lumina runs the checks below on its own schedule and points
                    the tunnel at the best server.
                  </p>
                </div>
                <Switch
                  checked={policy.enabled}
                  onCheckedChange={(enabled) =>
                    setPolicy((prev) => ({ ...prev, enabled }))
                  }
                  aria-label="Keep this group healthy on its own"
                />
              </div>

              <PolicySection
                title="Which server carries the traffic"
                description="The group points the tunnel at one server. This is how it picks it."
              >
                <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                  <PickButton
                    active={policy.pick === "latency"}
                    onClick={() =>
                      setPolicy((prev) => ({ ...prev, pick: "latency" }))
                    }
                    title="Fastest answer"
                    description="The server with the lowest ping"
                    icon={<Zap className="size-3.5" strokeWidth={1.6} aria-hidden="true" />}
                  />
                  <PickButton
                    active={policy.pick === "speed"}
                    onClick={() =>
                      setPolicy((prev) => ({ ...prev, pick: "speed" }))
                    }
                    title="Fastest download"
                    description="The server with the highest download speed"
                    icon={<Gauge className="size-3.5" strokeWidth={1.6} aria-hidden="true" />}
                  />
                </div>
                {policy.pick === "speed" && !policy.speedTestEnabled && (
                  <p className="text-[11px] leading-relaxed text-warning">
                    Ranking by download needs the speed test. Turn it on below,
                    or the group falls back to the fastest answer.
                  </p>
                )}
              </PolicySection>

              <PolicySection
                title="Ping test"
                description="A ping measures how fast a server answers. It is cheap, so it runs often."
              >
                <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
                  <NumberField
                    id="policy-test-minutes"
                    label="Run every (minutes)"
                    hint="How often the ping test runs"
                    value={policy.testMinutes}
                    min={5}
                    max={1440}
                    onChange={(v) =>
                      setPolicy((prev) => ({ ...prev, testMinutes: v }))
                    }
                  />
                  <NumberField
                    id="policy-max-latency"
                    label="Drop over (ms)"
                    hint="Slower servers leave the group"
                    value={policy.maxLatencyMs}
                    min={0}
                    max={10000}
                    onChange={(v) =>
                      setPolicy((prev) => ({ ...prev, maxLatencyMs: v }))
                    }
                  />
                  <NumberField
                    id="policy-test-limit"
                    label="Servers to ping (0 = all)"
                    hint="Limit the ping to the top servers"
                    value={policy.testLimit}
                    min={0}
                    max={1000}
                    onChange={(v) =>
                      setPolicy((prev) => ({ ...prev, testLimit: v }))
                    }
                  />
                  <NumberField
                    id="policy-max-members"
                    label="Keep fastest (0 = all)"
                    hint="How many servers stay in the group"
                    value={policy.maxMembers}
                    min={0}
                    max={500}
                    onChange={(v) =>
                      setPolicy((prev) => ({ ...prev, maxMembers: v }))
                    }
                  />
                </div>
                <div className="flex items-center justify-between gap-4">
                  <div className="min-w-0">
                    <div className="text-[13px]">Ping them at random</div>
                    <p className="mt-0.5 text-[11px] leading-snug text-muted-foreground">
                      Spreads the pings over the servers instead of always
                      measuring the same ones first.
                    </p>
                  </div>
                  <Switch
                    checked={policy.testRandom}
                    onCheckedChange={(testRandom) =>
                      setPolicy((prev) => ({ ...prev, testRandom }))
                    }
                    aria-label="Ping the servers at random"
                  />
                </div>
                <p className="text-[11px] leading-relaxed text-muted-foreground">
                  {policy.testLimit > 0
                    ? `Every run pings ${policy.testLimit} of the servers. The ones that are not pinged keep the result of their last test.`
                    : "Every run pings all the servers of the subscriptions."}
                </p>
              </PolicySection>

              <PolicySection
                title="Speed test"
                description="A speed test downloads data through a server to measure its throughput. It uses bandwidth, so it runs less often."
              >
                <div className="flex items-center justify-between gap-4">
                  <div className="min-w-0">
                    <div className="text-[13px]">Measure the speed</div>
                    <p className="mt-0.5 text-[11px] leading-snug text-muted-foreground">
                      {policy.speedTestEnabled
                        ? "The group runs a speed test on its own schedule."
                        : "Off: only the ping test runs, and the group ranks by ping."}
                    </p>
                  </div>
                  <Switch
                    checked={policy.speedTestEnabled}
                    onCheckedChange={(speedTestEnabled) =>
                      setPolicy((prev) => ({ ...prev, speedTestEnabled }))
                    }
                    aria-label="Measure the speed of the servers"
                  />
                </div>

                {policy.speedTestEnabled && (
                  <>
                    <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
                      <NumberField
                        id="policy-speed-interval"
                        label="Every (hours)"
                        hint="How often the speed test runs"
                        value={policy.speedTestIntervalHours}
                        min={1}
                        max={168}
                        onChange={(v) =>
                          setPolicy((prev) => ({
                            ...prev,
                            speedTestIntervalHours: v,
                          }))
                        }
                      />
                      <NumberField
                        id="policy-speed-limit"
                        label="Servers to measure"
                        hint="How many servers get the speed test"
                        value={policy.speedTestLimit}
                        min={1}
                        max={100}
                        onChange={(v) =>
                          setPolicy((prev) => ({
                            ...prev,
                            speedTestLimit: v,
                          }))
                        }
                      />
                      <NumberField
                        id="policy-speed-size"
                        label="Data per server (MB)"
                        hint="How much is downloaded per server"
                        value={policy.speedTestSizeMb}
                        min={1}
                        max={50}
                        onChange={(v) =>
                          setPolicy((prev) => ({
                            ...prev,
                            speedTestSizeMb: v,
                          }))
                        }
                      />
                      <Field>
                        <FieldLabel htmlFor="group-speed-direction">
                          What to measure
                        </FieldLabel>
                        <SelectField
                          value={policy.speedTestDirection}
                          onValueChange={(v) =>
                            setPolicy((prev) => ({
                              ...prev,
                              speedTestDirection: v,
                            }))
                          }
                          options={[
                            { value: "download", label: "Download" },
                            { value: "upload", label: "Upload" },
                            { value: "both", label: "Both" },
                          ]}
                          id="group-speed-direction"
                          className="w-full"
                        />
                      </Field>
                    </div>
                    {group.lastSpeedTestAt && (
                      <p className="text-[12px] text-muted-foreground">
                        Last speed test {formatRunTime(group.lastSpeedTestAt)}
                      </p>
                    )}
                  </>
                )}
              </PolicySection>

              <PolicySection
                title="Subscriptions"
                description="How often the server lists are fetched again from the providers."
              >
                <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
                  <NumberField
                    id="policy-update-hours"
                    label="Update every (hours)"
                    hint="0 never refreshes on its own"
                    value={policy.updateHours}
                    min={0}
                    max={168}
                    onChange={(v) =>
                      setPolicy((prev) => ({ ...prev, updateHours: v }))
                    }
                  />
                </div>
              </PolicySection>

              <div className="flex flex-col gap-3 rounded-xl border border-hairline bg-field px-3.5 py-3">
                <div className="text-[11px] font-medium uppercase tracking-wide text-muted-foreground">
                  In short
                </div>
                <p className="text-[13px] leading-relaxed">{policySummary(policy)}</p>
              </div>

              <div className="flex flex-wrap items-center gap-3">
                <Button type="button" onClick={() => onSavePolicy(policy)}>
                  Save policy
                </Button>
                {group.lastRunAt && (
                  <span className="text-[12px] text-muted-foreground">
                    Last run {formatRunTime(group.lastRunAt)}
                    {group.lastSummary ? ` — ${group.lastSummary}` : ""}
                  </span>
                )}
              </div>
            </CardContent>
          </Card>

          {/* ---------------------------------------------- servers */}
          <Card className="gap-0 py-0 shadow-none">
            <CardContent className="flex flex-col gap-4 p-4 sm:p-5">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                  <h2 className="font-heading text-sm font-semibold">Servers</h2>
                  <p className="mt-0.5 text-[13px] text-muted-foreground">
                    {inUse.length} of {view.servers.length} server
                    {view.servers.length === 1 ? "" : "s"} carry the traffic
                  </p>
                </div>
                <InputGroup className="h-8 w-full sm:w-64">
                  <InputGroupAddon align="inline-start">
                    <Search
                      className="size-3.5 text-muted-foreground"
                      strokeWidth={1.6}
                      aria-hidden="true"
                    />
                  </InputGroupAddon>
                  <InputGroupInput
                    type="text"
                    value={query}
                    onChange={(e) => setQuery(e.target.value)}
                    placeholder="Search servers"
                    aria-label="Search servers"
                  />
                </InputGroup>
              </div>

              {isSpeedRunning && (
                <div className="flex items-center gap-2 rounded-lg bg-field px-3 py-2 text-[13px] text-muted-foreground">
                  <Loader2 className="size-3.5 animate-spin" strokeWidth={1.6} aria-hidden="true" />
                  Speed test running
                </div>
              )}

              {servers.length === 0 ? (
                <p className="py-4 text-center text-[13px] text-muted-foreground">
                  {view.servers.length === 0
                    ? "Pick a subscription above to give this group its servers."
                    : "No server matches your search."}
                </p>
              ) : (
                <div className="divide-y divide-hairline">
                  {servers.map((server) => (
                    <ServerRow
                      key={`${server.profileId}:${server.nodeId}`}
                      server={server}
                      selectable={group.kind === "select"}
                      onSelect={() => onSelectServer(server.fingerprint)}
                    />
                  ))}
                </div>
              )}

              {!connected && (
                <p className="text-[12px] leading-relaxed text-muted-foreground">
                  The tunnel is down: the servers are measured over TCP instead
                  of through the core.
                </p>
              )}
              {settings.coreType !== "singBox" && group.kind !== "select" && (
                <p className="text-[12px] leading-relaxed text-muted-foreground">
                  The {settings.coreType === "xray" ? "Xray" : "PattCore"} core
                  balances the servers itself: it sends the traffic to the
                  fastest one that answers, and keeps the tunnel up while it
                  does so.
                </p>
              )}
            </CardContent>
          </Card>
        </div>
      </PageBody>

      <SpeedTestModal
        open={speedOpen}
        totalAvailable={inUse.length}
        initialDirection={
          settings.speedTestDirection as "download" | "upload" | "both"
        }
        initialSizeMb={settings.speedTestSizeMb}
        initialLimit={settings.speedTestLimit}
        onClose={() => setSpeedOpen(false)}
        onStart={(direction, sizeMb, limit) => {
          void onSpeedTest(direction, sizeMb, limit);
        }}
      />

      <AlertDialog
        open={pendingDelete !== null}
        onOpenChange={(open) => !open && onPendingDeleteChange(null)}
      >
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Delete this group?</AlertDialogTitle>
            <AlertDialogDescription>
              {pendingDelete
                ? `“${pendingDelete.group.name}” will be removed. The subscriptions inside it stay untouched.`
                : ""}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction
              onClick={(e) => {
                e.preventDefault();
                void onConfirmDelete();
              }}
              className="bg-destructive text-destructive-foreground hover:bg-destructive/90"
            >
              Delete group
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}

function PolicySection({
  title,
  description,
  children,
}: {
  title: string;
  description: string;
  children: React.ReactNode;
}) {
  return (
    <section className="flex flex-col gap-3 border-t border-hairline pt-5">
      <div className="min-w-0">
        <h3 className="font-heading text-[13px] font-semibold">{title}</h3>
        <p className="mt-0.5 max-w-lg text-[12px] leading-relaxed text-muted-foreground">
          {description}
        </p>
      </div>
      {children}
    </section>
  );
}

function PickButton({
  active,
  onClick,
  title,
  description,
  icon,
}: {
  active: boolean;
  onClick: () => void;
  title: string;
  description: string;
  icon: React.ReactNode;
}) {
  return (
    <button
      type="button"
      aria-pressed={active}
      onClick={onClick}
      className={`flex items-start gap-3 rounded-xl border p-3 text-left transition-colors ${
        active
          ? "border-primary/50 bg-primary/5"
          : "border-hairline hover:border-hairline-strong"
      }`}
    >
      <span
        className={`mt-0.5 shrink-0 ${
          active ? "text-primary" : "text-muted-foreground"
        }`}
      >
        {icon}
      </span>
      <span className="min-w-0">
        <span className="block text-[13px] font-medium">{title}</span>
        <span className="block text-[11px] text-muted-foreground">
          {description}
        </span>
      </span>
    </button>
  );
}

function NumberField({
  id,
  label,
  hint,
  value,
  min,
  max,
  onChange,
}: {
  id: string;
  label: string;
  hint?: string;
  value: number;
  min: number;
  max: number;
  onChange: (value: number) => void;
}) {
  return (
    <Field>
      <FieldLabel htmlFor={id}>{label}</FieldLabel>
      <Input
        id={id}
        type="number"
        min={min}
        max={max}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
        className="tabular-nums"
      />
      {hint && (
        <p className="text-[11px] leading-snug text-muted-foreground">{hint}</p>
      )}
    </Field>
  );
}

function ServerRow({
  server,
  selectable,
  onSelect,
}: {
  server: GroupServer;
  selectable: boolean;
  onSelect: () => void;
}) {
  const lat = latencyTone(server.latencyMs);
  const hasSpeed =
    server.speedMbps !== undefined && server.speedMbps !== null;

  return (
    <div className="flex items-center gap-3 py-2.5">
      <div className="min-w-0 flex-1">
        <div className="flex min-w-0 items-center gap-2">
          <span className="truncate text-[13px] font-medium">{server.name}</span>
          {server.countryCode && (
            <span className="font-mono text-[11px] text-muted-foreground">
              {server.countryCode}
            </span>
          )}
          {server.active && (
            <Check
              className="size-3.5 shrink-0 text-success"
              strokeWidth={2.25}
              aria-hidden="true"
            />
          )}
          {!server.inGroup && (
            <span className="shrink-0 rounded-[5px] bg-muted px-1.5 py-0.5 text-[10px] text-muted-foreground">
              dropped
            </span>
          )}
        </div>
        <div className="mt-0.5 flex min-w-0 items-center gap-1.5">
          <ProtocolBadge protocol={server.protocol} />
          <span className="truncate font-mono text-[11px] text-muted-foreground">
            {server.profileName} · {server.server}:{server.port}
          </span>
        </div>
      </div>

      {hasSpeed && (
        <span className="shrink-0 font-mono text-[11px] tabular-nums text-muted-foreground">
          ↓{server.speedMbps!.toFixed(1)}
          {server.uploadMbps ? ` ↑${server.uploadMbps.toFixed(1)}` : ""}
        </span>
      )}

      <span className="flex w-16 shrink-0 justify-end">
        <SignalBars latencyMs={server.latencyMs} />
      </span>
      <span
        className={`w-12 shrink-0 text-right font-mono text-[11px] tabular-nums ${lat.colorClass}`}
      >
        {lat.label}
      </span>

      {selectable && !server.active && server.inGroup && (
        <Button type="button" size="sm" variant="outline" onClick={onSelect}>
          Use
        </Button>
      )}
    </div>
  );
}
