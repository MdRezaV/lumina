import { useEffect, useMemo, useState } from "react";
import {
  Activity,
  ArrowLeft,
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
} from "lucide-react";
import { Select } from "../components/Select";
import { SignalBars } from "../components/SignalBars";
import { SpeedTestModal } from "../components/SpeedTestModal";
import { ToggleSwitch } from "../components/ToggleSwitch";
import { formatBytes, latencyTone } from "../lib/format";
import { useLumina } from "../store/useLuminaStore";
import type {
  GroupAutoPolicy,
  GroupKind,
  GroupServer,
  GroupView,
  Profile,
  SpeedTestDirection,
} from "../types/lumina";

const KIND_OPTIONS: { value: GroupKind; label: string; hint: string }[] = [
  {
    value: "urlTest",
    label: "Auto Best",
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
  return KIND_OPTIONS.find((o) => o.value === kind)?.label ?? "Auto Best";
}

function formatRunTime(value?: string | null): string {
  if (!value) return "";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleString();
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

  const selected = useMemo(
    () => groups.find((g) => g.group.id === selectedId) ?? null,
    [groups, selectedId]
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

  const handleDelete = async (view: GroupView) => {
    if (!window.confirm(`Delete the group "${view.group.name}"?`)) return;
    try {
      await deleteGroup(view.group.id);
      setSelectedId(null);
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const handleUse = async (view: GroupView) => {
    try {
      await setActiveGroup(view.isActive ? null : view.group.id);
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
        onDelete={() => handleDelete(selected)}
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
      />
    );
  }

  return (
    <div className="h-full flex flex-col overflow-hidden">
      <header className="shrink-0 px-5 sm:px-6 pt-5 pb-4 border-b border-[var(--border-hairline)] flex items-start justify-between gap-4">
        <div className="min-w-0">
          <h1 className="text-xl font-medium tracking-tight text-[var(--text-primary)]">
            Groups
          </h1>
          <p className="text-[13px] text-[var(--text-muted)] mt-1 max-w-xl">
            A group takes its servers from the subscriptions you pick. Lumina can
            keep it healthy on its own, or let you choose the server by hand.
          </p>
        </div>
        <button
          type="button"
          onClick={() => setCreating((prev) => !prev)}
          className="btn-primary h-9 flex items-center gap-2 px-4 rounded-lg text-sm font-medium shrink-0 cursor-pointer"
        >
          <Plus className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
          <span>New group</span>
        </button>
      </header>

      <div className="flex-1 overflow-y-auto px-5 sm:px-6 py-5">
        {creating && (
          <div className="surface-card rounded-2xl p-5 mb-5 max-w-3xl space-y-4">
            <div>
              <h2 className="text-[15px] font-medium text-[var(--text-primary)]">
                New group
              </h2>
              <p className="text-[13px] text-[var(--text-muted)] mt-0.5">
                Give it a name, choose how it picks its server, and pick the
                subscriptions it takes its servers from.
              </p>
            </div>

            <div className="flex flex-wrap items-end gap-3">
              <label className="flex-1 min-w-[220px] space-y-1.5">
                <span className="text-xs text-[var(--text-secondary)]">Name</span>
                <input
                  type="text"
                  value={newName}
                  autoFocus
                  maxLength={80}
                  onChange={(e) => setNewName(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") handleCreate();
                  }}
                  placeholder="My group"
                  className="surface-input w-full h-10 px-3.5 rounded-lg text-sm placeholder:text-[var(--text-muted)]"
                />
              </label>
              <div className="w-full sm:w-48">
                <Select<GroupKind>
                  ariaLabel="Group type"
                  value={newKind}
                  onChange={(v) => setNewKind(v)}
                  options={KIND_OPTIONS.map((o) => ({
                    value: o.value,
                    label: o.label,
                  }))}
                />
              </div>
            </div>
            <p className="text-xs text-[var(--text-muted)] -mt-2">
              {KIND_OPTIONS.find((o) => o.value === newKind)?.hint}
            </p>

            <SubscriptionList
              profiles={profiles}
              selected={newProfiles}
              onToggle={(id) =>
                setNewProfiles((prev) =>
                  prev.includes(id)
                    ? prev.filter((p) => p !== id)
                    : [...prev, id]
                )
              }
            />

            <div className="flex items-center gap-2 pt-1">
              <button
                type="button"
                onClick={handleCreate}
                disabled={busy || !newName.trim()}
                className="btn-primary h-10 px-5 rounded-lg text-sm font-medium disabled:opacity-50 cursor-pointer"
              >
                {busy ? (
                  <Loader2 className="w-3.5 h-3.5 animate-spin" strokeWidth={1.5} aria-hidden="true" />
                ) : null}
                <span>Create group</span>
              </button>
              <button
                type="button"
                onClick={() => setCreating(false)}
                className="btn-secondary h-10 px-5 rounded-lg text-sm font-medium cursor-pointer"
              >
                Cancel
              </button>
            </div>
          </div>
        )}

        {groups.length === 0 && !creating ? (
          <div className="surface-card rounded-2xl px-6 py-14 text-center max-w-xl mx-auto">
            <div className="w-12 h-12 rounded-2xl bg-[var(--bg-raised)] border border-[var(--border-hairline)] flex items-center justify-center mx-auto">
              <Layers
                className="w-5 h-5 text-[var(--text-muted)]"
                strokeWidth={1.5}
                aria-hidden="true"
              />
            </div>
            <div className="mt-4 text-[15px] font-medium text-[var(--text-primary)]">
              No groups yet
            </div>
            <p className="mt-1.5 text-[13px] text-[var(--text-secondary)] max-w-sm mx-auto">
              A group bundles the servers of your subscriptions into one place,
              so you can switch between them or let Lumina pick the fastest.
            </p>
            <button
              type="button"
              onClick={() => setCreating(true)}
              className="btn-primary h-10 px-5 rounded-lg text-sm font-medium mt-5 cursor-pointer"
            >
              <Plus className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
              <span>Create your first group</span>
            </button>
          </div>
        ) : (
          <div className="grid grid-cols-1 lg:grid-cols-2 gap-3 max-w-5xl">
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
    <div className="surface-card rounded-2xl p-4 flex flex-col gap-3.5">
      <div className="flex items-start justify-between gap-3">
        <button
          type="button"
          onClick={onOpen}
          className="min-w-0 flex-1 text-left cursor-pointer group"
        >
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-[15px] font-medium text-[var(--text-primary)] truncate">
              {group.name}
            </span>
            <span className="text-[11px] px-2 py-0.5 rounded-full bg-[var(--bg-raised)] text-[var(--text-secondary)]">
              {kindLabel(group.kind)}
            </span>
            {group.kind !== "select" && (
              <span className="text-[11px] px-2 py-0.5 rounded-full bg-[var(--bg-raised)] text-[var(--text-muted)]">
                {group.auto.pick === "speed" ? "fastest download" : "fastest answer"}
              </span>
            )}
            {view.isActive && (
              <span className="text-[11px] px-2 py-0.5 rounded-full bg-[var(--positive-soft)] text-[var(--positive)]">
                in use
              </span>
            )}
            {group.auto.enabled && (
              <span className="text-[11px] px-2 py-0.5 rounded-full bg-[var(--bg-raised)] text-[var(--text-muted)]">
                auto
              </span>
            )}
          </div>
          <div className="text-[13px] text-[var(--text-muted)] mt-1">
            {subscriptions.length === 0
              ? "No subscription picked yet"
              : `${subscriptions.length} subscription${
                  subscriptions.length === 1 ? "" : "s"
                } · ${activeServers}/${view.servers.length} server${
                  activeServers === 1 ? "" : "s"
                } in use`}
          </div>
        </button>

        <button
          type="button"
          onClick={onUse}
          disabled={!view.isActive && view.servers.length === 0}
          className={`h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium shrink-0 disabled:opacity-40 cursor-pointer ${
            view.isActive ? "btn-secondary" : "btn-primary"
          }`}
        >
          {view.isActive ? (
            <Power className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
          ) : (
            <Play className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
          )}
          <span>{view.isActive ? "Stop using" : "Use group"}</span>
        </button>
      </div>

      {subscriptions.length > 0 && (
        <div className="flex flex-wrap gap-1.5">
          {subscriptions.map((profile) => (
            <span
              key={profile.id}
              className="text-[11px] px-2 py-1 rounded-md bg-[var(--bg-raised)] text-[var(--text-secondary)]"
            >
              {profile.name}
            </span>
          ))}
        </div>
      )}

      <div className="text-[11px] text-[var(--text-muted)] space-y-0.5">
        {group.lastSummary && <div className="truncate">{group.lastSummary}</div>}
        {group.auto.speedTestEnabled && group.lastSpeedTestAt && (
          <div className="truncate">
            Speed test {formatRunTime(group.lastSpeedTestAt)}
          </div>
        )}
      </div>
    </div>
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
      <div className="text-[13px] text-[var(--text-muted)] py-3">
        You have no subscription yet. Add one in Profiles first.
      </div>
    );
  }

  return (
    <div className="rounded-xl border border-[var(--border-hairline)] overflow-hidden divide-y divide-[var(--border-hairline)]">
      {profiles.map((profile) => {
        const isPicked = selected.includes(profile.id);
        const isOpen = open === profile.id;
        const info = profile.subscriptionInfo;
        const used = (info?.upload ?? 0) + (info?.download ?? 0);
        const total = info?.total ?? 0;
        const usagePct = total > 0 ? Math.min(100, (used / total) * 100) : 0;
        const countries = countCountries(profile);

        return (
          <div key={profile.id} className="bg-[var(--bg-app)]">
            <div className="flex items-center gap-3 px-3.5 py-2.5">
              <label className="flex items-center gap-3 min-w-0 flex-1 cursor-pointer">
                <input
                  type="checkbox"
                  checked={isPicked}
                  onChange={() => onToggle(profile.id)}
                  aria-label={`Use the subscription ${profile.name}`}
                  className="w-4 h-4 shrink-0 accent-[var(--btn-primary-bg)]"
                />
                <span className="min-w-0">
                  <span className="flex items-center gap-2 min-w-0">
                    <span className="text-[13px] font-medium text-[var(--text-primary)] truncate">
                      {profile.name}
                    </span>
                    {isPicked && (
                      <span className="text-[10px] px-1.5 py-0.5 rounded bg-[var(--positive-soft)] text-[var(--positive)] shrink-0">
                        in the group
                      </span>
                    )}
                  </span>
                  <span className="block text-[11px] text-[var(--text-muted)] truncate">
                    {profile.nodes.length} server{profile.nodes.length === 1 ? "" : "s"}
                    {info?.total ? ` · ${formatBytes(used)} of ${formatBytes(total)}` : ""}
                    {` · updated ${relativeTime(profile.lastUpdated)}`}
                  </span>
                </span>
              </label>

              <button
                type="button"
                onClick={() => setOpen(isOpen ? null : profile.id)}
                aria-expanded={isOpen}
                aria-label={`Details of ${profile.name}`}
                className="h-8 px-2 rounded-lg interactive-hover text-[var(--text-muted)] hover:text-[var(--text-primary)] flex items-center gap-1 shrink-0 cursor-pointer"
              >
                <span className="text-[11px]">Details</span>
                <ChevronDown
                  className={`w-3.5 h-3.5 transition-transform duration-150 ${
                    isOpen ? "rotate-180" : ""
                  }`}
                  strokeWidth={1.5}
                  aria-hidden="true"
                />
              </button>
            </div>

            {isOpen && (
              <div className="px-3.5 pb-3.5 pt-1 space-y-3">
                {total > 0 && (
                  <div className="space-y-1.5">
                    <div className="h-1 w-full rounded-full bg-[var(--bg-raised)] overflow-hidden">
                      <div
                        className="h-full rounded-full bg-[var(--text-primary)]"
                        style={{ width: `${usagePct}%` }}
                      />
                    </div>
                    <div className="flex justify-between text-[11px] text-[var(--text-muted)] tabular-nums">
                      <span>
                        {formatBytes(used)} used ({usagePct.toFixed(0)}%)
                      </span>
                      <span>{formatBytes(total)} total</span>
                    </div>
                  </div>
                )}

                <div className="grid grid-cols-2 sm:grid-cols-3 gap-x-4 gap-y-2 text-[11px]">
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
                  <div className="space-y-1.5">
                    <span className="text-[11px] text-[var(--text-secondary)]">
                      Where the servers are
                    </span>
                    <div className="flex flex-wrap gap-1.5">
                      {countries.map(([code, count]) => (
                        <span
                          key={code}
                          className="text-[11px] px-2 py-0.5 rounded-md bg-[var(--bg-raised)] text-[var(--text-secondary)] tabular-nums"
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
      <div className="text-[var(--text-muted)]">{label}</div>
      <div
        className={`text-[var(--text-secondary)] ${mono ? "font-mono" : ""} ${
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
    limit: number
  ) => Promise<void>;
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
        s.protocol.toLowerCase().includes(needle)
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
    <div className="h-full flex flex-col overflow-hidden">
      <header className="shrink-0 px-5 sm:px-6 pt-5 pb-4 border-b border-[var(--border-hairline)] space-y-4">
        <button
          type="button"
          onClick={onBack}
          className="inline-flex items-center gap-1.5 text-[13px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
        >
          <ArrowLeft className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
          <span>All groups</span>
        </button>

        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="min-w-0 flex-1 flex flex-wrap items-center gap-3">
            <input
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
              aria-label="Group name"
              className="surface-input h-11 px-3.5 rounded-xl text-lg font-medium min-w-0 flex-1 max-w-md"
            />
            <div className="w-full sm:w-48 shrink-0">
              <Select<GroupKind>
                ariaLabel="Group type"
                value={group.kind}
                onChange={(kind) => onKind(kind)}
                options={KIND_OPTIONS.map((o) => ({
                  value: o.value,
                  label: o.label,
                }))}
              />
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2 shrink-0">
            <button
              type="button"
              onClick={onUse}
              disabled={!view.isActive && view.servers.length === 0}
              className={`h-9 flex items-center gap-2 px-4 rounded-lg text-sm font-medium disabled:opacity-40 cursor-pointer ${
                view.isActive ? "btn-secondary" : "btn-primary"
              }`}
            >
              {view.isActive ? (
                <Power className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
              ) : (
                <Play className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
              )}
              <span>{view.isActive ? "Stop using" : "Use group"}</span>
            </button>
            <button
              type="button"
              onClick={() => setSpeedOpen(true)}
              disabled={inUse.length === 0}
              className="btn-secondary h-9 flex items-center gap-2 px-4 rounded-lg text-sm font-medium disabled:opacity-40 cursor-pointer"
            >
              <Gauge className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
              <span>Speed test</span>
            </button>
            <button
              type="button"
              onClick={onDelete}
              aria-label="Delete group"
              className="w-9 h-9 flex items-center justify-center rounded-lg interactive-hover text-[var(--text-muted)] hover:text-[var(--negative)] cursor-pointer"
            >
              <Trash2 className="w-4 h-4" strokeWidth={1.5} aria-hidden="true" />
            </button>
          </div>
        </div>
      </header>

      <div className="flex-1 overflow-y-auto px-5 sm:px-6 py-5 space-y-4 max-w-5xl">
        {view.needsReconnect && (
          <div className="surface-card rounded-2xl px-4 py-3 text-[13px] text-[var(--text-secondary)] border border-[var(--warning)]">
            The server this group points at is not in the running configuration
            yet. Reconnect to use it.
          </div>
        )}

        {/* Subscriptions */}
        <section className="surface-card rounded-2xl p-5 space-y-4">
          <div className="flex items-start justify-between gap-4">
            <div>
              <h2 className="text-[15px] font-medium text-[var(--text-primary)]">
                Subscriptions
              </h2>
              <p className="text-[13px] text-[var(--text-muted)] mt-0.5">
                The servers of these subscriptions are the servers of the group.
                Pick more than one to mix them.
              </p>
            </div>
          </div>
          <div className="flex items-center justify-between gap-3">
            <span className="text-xs text-[var(--text-secondary)]">
              The group takes its servers from the subscriptions that are
              checked
            </span>
            <span className="text-[11px] text-[var(--text-muted)] tabular-nums shrink-0">
              {group.profileIds.length} of {profiles.length} picked
            </span>
          </div>
          <SubscriptionList
            profiles={profiles}
            selected={group.profileIds}
            onToggle={onToggleProfile}
          />
        </section>

        {/* Auto-management */}
        <section className="surface-card rounded-2xl p-5 space-y-4">
          <div className="flex flex-wrap items-start justify-between gap-3">
            <div className="min-w-0">
              <h2 className="text-[15px] font-medium text-[var(--text-primary)]">
                Auto-management
              </h2>
              <p className="text-[13px] text-[var(--text-muted)] mt-0.5 max-w-lg">
                Lumina keeps the subscriptions updated, tests their servers and
                leaves only the healthy ones that answer fast enough.
              </p>
            </div>
            <button
              type="button"
              onClick={handleRun}
              disabled={running || !policy.enabled}
              className="btn-secondary h-9 flex items-center gap-2 px-4 rounded-lg text-sm font-medium disabled:opacity-40 cursor-pointer shrink-0"
              title={
                policy.enabled
                  ? "Update the subscriptions, test every server, then rebuild the group"
                  : "Turn auto-management on first"
              }
            >
              {running ? (
                <Loader2 className="w-3.5 h-3.5 animate-spin" strokeWidth={1.5} aria-hidden="true" />
              ) : (
                <Activity className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
              )}
              <span>Test now</span>
            </button>
          </div>

          <ToggleSwitch
            checked={policy.enabled}
            onChange={(enabled) => setPolicy((prev) => ({ ...prev, enabled }))}
            label="Keep this group healthy on its own"
          />

          <div className="space-y-2">
            <span className="text-xs text-[var(--text-secondary)]">
              The server that carries the traffic is the
            </span>
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
              <PickButton
                active={policy.pick === "latency"}
                onClick={() => setPolicy((prev) => ({ ...prev, pick: "latency" }))}
                title="Fastest answer"
                description="The server that answers the fastest"
                icon={<Zap className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />}
              />
              <PickButton
                active={policy.pick === "speed"}
                onClick={() => setPolicy((prev) => ({ ...prev, pick: "speed" }))}
                title="Fastest download"
                description="The server that downloads the fastest"
                icon={<Gauge className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />}
              />
            </div>
          </div>

          <div className="grid grid-cols-2 lg:grid-cols-4 gap-3">
            <NumberField
              label="Update every (hours)"
              value={policy.updateHours}
              min={0}
              max={168}
              onChange={(v) => setPolicy((prev) => ({ ...prev, updateHours: v }))}
            />
            <NumberField
              label="Test every (minutes)"
              value={policy.testMinutes}
              min={5}
              max={1440}
              onChange={(v) => setPolicy((prev) => ({ ...prev, testMinutes: v }))}
            />
            <NumberField
              label="Max latency (ms)"
              value={policy.maxLatencyMs}
              min={0}
              max={10000}
              onChange={(v) => setPolicy((prev) => ({ ...prev, maxLatencyMs: v }))}
            />
            <NumberField
              label="Keep the fastest"
              value={policy.maxMembers}
              min={0}
              max={500}
              onChange={(v) => setPolicy((prev) => ({ ...prev, maxMembers: v }))}
            />
          </div>

          {/* How many servers are measured */}
          <div className="space-y-3 rounded-xl bg-[var(--bg-app)] border border-[var(--border-hairline)] px-3.5 py-3">
            <div className="flex flex-wrap items-end gap-3">
              <div className="w-full sm:w-44">
                <NumberField
                  label="Servers to test (0 = all)"
                  value={policy.testLimit}
                  min={0}
                  max={1000}
                  onChange={(v) =>
                    setPolicy((prev) => ({ ...prev, testLimit: v }))
                  }
                />
              </div>
              <div className="flex-1 min-w-[220px]">
                <ToggleSwitch
                  checked={policy.testRandom}
                  onChange={(testRandom) =>
                    setPolicy((prev) => ({ ...prev, testRandom }))
                  }
                  label="Pick them at random"
                  description="The servers are drawn at random, so the same ones are not measured over and over."
                />
              </div>
            </div>
            <p className="text-[11px] text-[var(--text-muted)]">
              {policy.testLimit > 0
                ? `Every run measures ${policy.testLimit} of the servers${
                    policy.testRandom
                      ? ", drawn at random"
                      : ", in the order of the subscriptions"
                  }. The servers that are not measured keep the result of their last test.`
                : "Every run measures all the servers of the subscriptions."}
            </p>
          </div>

          {/* Speed test */}
          <div className="space-y-3 pt-1 border-t border-[var(--border-hairline)]">
            <ToggleSwitch
              checked={policy.speedTestEnabled}
              onChange={(speedTestEnabled) =>
                setPolicy((prev) => ({ ...prev, speedTestEnabled }))
              }
              label="Measure the speed of the servers"
              description="Runs on its own core: the tunnel keeps the server it has while the measurement runs."
            />

            {policy.speedTestEnabled && (
              <>
                <div className="grid grid-cols-2 lg:grid-cols-4 gap-3">
                  <NumberField
                    label="Every (hours)"
                    value={policy.speedTestIntervalHours}
                    min={1}
                    max={168}
                    onChange={(v) =>
                      setPolicy((prev) => ({ ...prev, speedTestIntervalHours: v }))
                    }
                  />
                  <NumberField
                    label="Data per server (MB)"
                    value={policy.speedTestSizeMb}
                    min={1}
                    max={50}
                    onChange={(v) =>
                      setPolicy((prev) => ({ ...prev, speedTestSizeMb: v }))
                    }
                  />
                  <NumberField
                    label="Servers to measure"
                    value={policy.speedTestLimit}
                    min={1}
                    max={100}
                    onChange={(v) =>
                      setPolicy((prev) => ({ ...prev, speedTestLimit: v }))
                    }
                  />
                  <label className="space-y-1.5">
                    <span className="text-[11px] text-[var(--text-secondary)]">
                      What to measure
                    </span>
                    <Select<SpeedTestDirection>
                      ariaLabel="What the speed test measures"
                      value={policy.speedTestDirection}
                      onChange={(v) =>
                        setPolicy((prev) => ({ ...prev, speedTestDirection: v }))
                      }
                      options={[
                        { value: "download", label: "Download" },
                        { value: "upload", label: "Upload" },
                        { value: "both", label: "Both" },
                      ]}
                    />
                  </label>
                </div>
                {group.lastSpeedTestAt && (
                  <div className="text-[12px] text-[var(--text-muted)]">
                    Last speed test {formatRunTime(group.lastSpeedTestAt)}
                  </div>
                )}
              </>
            )}
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => onSavePolicy(policy)}
              className="btn-primary h-9 px-4 rounded-lg text-sm font-medium cursor-pointer"
            >
              Save
            </button>
            {group.lastRunAt && (
              <span className="text-[12px] text-[var(--text-muted)]">
                Last run {formatRunTime(group.lastRunAt)}
                {group.lastSummary ? ` — ${group.lastSummary}` : ""}
              </span>
            )}
          </div>
        </section>

        {/* Servers */}
        <section className="surface-card rounded-2xl p-5 space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div>
              <h2 className="text-[15px] font-medium text-[var(--text-primary)]">
                Servers
              </h2>
              <p className="text-[13px] text-[var(--text-muted)] mt-0.5">
                {inUse.length} of {view.servers.length} server
                {view.servers.length === 1 ? "" : "s"} carry the traffic
              </p>
            </div>
            <div className="relative w-full sm:w-64">
              <Search
                className="w-4 h-4 text-[var(--text-muted)] absolute left-3 top-1/2 -translate-y-1/2"
                strokeWidth={1.5}
                aria-hidden="true"
              />
              <input
                type="text"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Search servers"
                aria-label="Search servers"
                className="surface-input w-full h-9 pl-9 pr-3 rounded-lg text-[13px] placeholder:text-[var(--text-muted)]"
              />
            </div>
          </div>

          {isSpeedRunning && (
            <div className="surface-raised rounded-xl px-4 py-2.5 text-[13px] text-[var(--text-secondary)] flex items-center gap-2">
              <Loader2 className="w-3.5 h-3.5 animate-spin" strokeWidth={1.5} aria-hidden="true" />
              <span>Speed test running…</span>
            </div>
          )}

          {servers.length === 0 ? (
            <div className="text-[13px] text-[var(--text-muted)] py-4 text-center">
              {view.servers.length === 0
                ? "Pick a subscription above to give this group its servers."
                : "No server matches your search."}
            </div>
          ) : (
            <div className="divide-y divide-[var(--border-hairline)]">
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
            <div className="text-[12px] text-[var(--text-muted)]">
              The tunnel is down: the servers are measured over TCP instead of
              through the core.
            </div>
          )}
          {settings.coreType !== "singBox" && group.kind !== "select" && (
            <div className="text-[12px] text-[var(--text-muted)]">
              The {settings.coreType === "xray" ? "Xray" : "PattCore"} core
              balances the servers itself: it sends the traffic to the fastest
              one that answers, and keeps the tunnel up while it does so.
            </div>
          )}
        </section>
      </div>

      <SpeedTestModal
        open={speedOpen}
        totalAvailable={inUse.length}
        initialDirection={settings.speedTestDirection as "download" | "upload" | "both"}
        initialSizeMb={settings.speedTestSizeMb}
        initialLimit={settings.speedTestLimit}
        onClose={() => setSpeedOpen(false)}
        onStart={(direction, sizeMb, limit) => {
          void onSpeedTest(direction, sizeMb, limit);
        }}
      />
    </div>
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
      className={`flex items-start gap-3 p-3 rounded-xl text-left transition-colors duration-150 cursor-pointer ${
        active
          ? "surface-raised border border-[var(--border-strong)]"
          : "border border-[var(--border-hairline)] interactive-hover"
      }`}
    >
      <span
        className={`mt-0.5 shrink-0 ${
          active ? "text-[var(--text-primary)]" : "text-[var(--text-muted)]"
        }`}
      >
        {icon}
      </span>
      <span className="min-w-0">
        <span className="block text-[13px] font-medium text-[var(--text-primary)]">
          {title}
        </span>
        <span className="block text-[11px] text-[var(--text-muted)]">{description}</span>
      </span>
    </button>
  );
}

function NumberField({
  label,
  value,
  min,
  max,
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  onChange: (value: number) => void;
}) {
  return (
    <label className="space-y-1.5">
      <span className="text-[11px] text-[var(--text-secondary)]">{label}</span>
      <input
        type="number"
        min={min}
        max={max}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
        className="surface-input w-full h-9 px-3 rounded-lg text-sm tabular-nums"
      />
    </label>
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
        <div className="flex items-center gap-2 min-w-0">
          <span className="text-[13px] text-[var(--text-primary)] truncate">
            {server.name}
          </span>
          {server.countryCode && (
            <span className="text-[11px] text-[var(--text-muted)]">
              {server.countryCode}
            </span>
          )}
          {server.active && (
            <Check
              className="w-3.5 h-3.5 text-[var(--positive)] shrink-0"
              strokeWidth={2}
              aria-hidden="true"
            />
          )}
          {!server.inGroup && (
            <span className="text-[11px] px-1.5 py-0.5 rounded bg-[var(--bg-raised)] text-[var(--text-muted)] shrink-0">
              dropped
            </span>
          )}
        </div>
        <div className="text-[11px] text-[var(--text-muted)] truncate">
          {server.profileName} · {server.server}:{server.port} · {server.protocol}
        </div>
      </div>

      {hasSpeed && (
        <span className="text-[11px] tabular-nums text-[var(--text-secondary)] shrink-0">
          ↓{server.speedMbps!.toFixed(1)}
          {server.uploadMbps ? ` ↑${server.uploadMbps.toFixed(1)}` : ""}
        </span>
      )}

      <span className="shrink-0 w-16 flex justify-end">
        <SignalBars latencyMs={server.latencyMs} />
      </span>
      <span
        className={`text-[11px] tabular-nums w-12 text-right shrink-0 ${lat.colorClass}`}
      >
        {lat.label}
      </span>

      {selectable && !server.active && server.inGroup && (
        <button
          type="button"
          onClick={onSelect}
          className="btn-secondary h-8 px-3 rounded-lg text-[13px] font-medium shrink-0 cursor-pointer"
        >
          Use
        </button>
      )}
    </div>
  );
}

export function GroupIcon() {
  return <Zap className="w-4 h-4" strokeWidth={1.5} aria-hidden="true" />;
}
