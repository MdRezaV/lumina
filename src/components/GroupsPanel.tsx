import { useEffect, useMemo, useState } from "react";
import {
  Activity,
  Check,
  ChevronDown,
  ChevronUp,
  Loader2,
  Play,
  Plus,
  Power,
  RefreshCw,
  Trash2,
  X,
} from "lucide-react";
import { Select } from "../components/Select";
import { SignalBars } from "../components/SignalBars";
import { ToggleSwitch } from "../components/ToggleSwitch";
import { latencyTone } from "../lib/format";
import { useLumina } from "../store/useLuminaStore";
import type {
  GroupAutoPolicy,
  GroupCandidate,
  GroupKind,
  GroupView,
} from "../types/lumina";

const KIND_OPTIONS: { value: GroupKind; label: string; hint: string }[] = [
  {
    value: "urlTest",
    label: "Auto Best",
    hint: "The fastest healthy server of the group carries the traffic.",
  },
  {
    value: "select",
    label: "Select",
    hint: "You pick the active server of the group by hand.",
  },
  {
    value: "fallback",
    label: "Fallback",
    hint: "The first healthy server in the list carries the traffic.",
  },
];

function kindLabel(kind: GroupKind): string {
  return KIND_OPTIONS.find((o) => o.value === kind)?.label ?? "Auto Best";
}

function candidateKey(profileId: string, fingerprint: string): string {
  return `${profileId}:${fingerprint}`;
}

export function GroupsPanel() {
  const {
    groups,
    activeGroupId,
    profiles,
    connection,
    createGroup,
    updateGroup,
    deleteGroup,
    addGroupMembers,
    addProfileToGroup,
    removeGroupMember,
    moveGroupMember,
    selectGroupMember,
    setActiveGroup,
    saveGroupPolicy,
    listGroupCandidates,
    runGroupPolicy,
    showToast,
  } = useLumina();

  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [newName, setNewName] = useState("");
  const [newKind, setNewKind] = useState<GroupKind>("urlTest");
  const [query, setQuery] = useState("");
  const [profileFilter, setProfileFilter] = useState("");
  const [candidates, setCandidates] = useState<GroupCandidate[]>([]);
  const [picked, setPicked] = useState<string[]>([]);
  const [loadingCandidates, setLoadingCandidates] = useState(false);
  const [testing, setTesting] = useState(false);

  const selected = useMemo(
    () => groups.find((g) => g.group.id === selectedId) ?? null,
    [groups, selectedId]
  );

  // Load the servers that can be added to the selected group.
  useEffect(() => {
    if (!selectedId) {
      setCandidates([]);
      return;
    }
    let cancelled = false;
    setLoadingCandidates(true);
    const timer = setTimeout(async () => {
      try {
        const list = await listGroupCandidates(query, profileFilter || undefined);
        if (!cancelled) setCandidates(list);
      } catch (err) {
        if (!cancelled) showToast(String(err), "error");
      } finally {
        if (!cancelled) setLoadingCandidates(false);
      }
    }, 250);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [selectedId, query, profileFilter, listGroupCandidates, showToast]);

  const memberFingerprints = useMemo(() => {
    const set = new Set<string>();
    selected?.members.forEach((m) => set.add(candidateKey(m.profileId, m.fingerprint)));
    return set;
  }, [selected]);

  const addableCandidates = useMemo(
    () => candidates.filter((c) => !memberFingerprints.has(candidateKey(c.profileId, c.fingerprint))),
    [candidates, memberFingerprints]
  );

  const handleCreate = async () => {
    const name = newName.trim();
    if (!name) return;
    try {
      await createGroup(name, newKind);
      setNewName("");
      setCreating(false);
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const handleDelete = async (view: GroupView) => {
    if (!window.confirm(`Delete the group "${view.group.name}"?`)) return;
    try {
      await deleteGroup(view.group.id);
      if (selectedId === view.group.id) setSelectedId(null);
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const handleAddSelected = async () => {
    if (!selected || picked.length === 0) return;
    const members = addableCandidates
      .filter((c) => picked.includes(candidateKey(c.profileId, c.fingerprint)))
      .map((c) => ({ profileId: c.profileId, fingerprint: c.fingerprint }));
    if (members.length === 0) return;
    try {
      await addGroupMembers(selected.group.id, members);
      setPicked([]);
      showToast(`Added ${members.length} server(s)`, "success");
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const handleRun = async (view: GroupView) => {
    setTesting(true);
    try {
      await runGroupPolicy(view.group.id, true);
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setTesting(false);
    }
  };

  return (
    <div className="flex-1 overflow-y-auto pr-1 space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-medium tracking-tight text-[var(--text-primary)]">
            Groups
          </h1>
          <p className="text-sm text-[var(--text-muted)] tabular-nums mt-0.5">
            {groups.length} group{groups.length === 1 ? "" : "s"}
            {activeGroupId ? " · one is active" : ""}
          </p>
        </div>
        <button
          type="button"
          onClick={() => setCreating((prev) => !prev)}
          className="btn-primary h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium cursor-pointer"
        >
          <Plus className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
          <span>New group</span>
        </button>
      </div>

      {creating && (
        <div className="surface-card rounded-xl p-4 space-y-3">
          <div className="flex flex-wrap items-end gap-3">
            <label className="flex-1 min-w-[200px] space-y-1.5">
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
                options={KIND_OPTIONS.map((o) => ({ value: o.value, label: o.label }))}
              />
            </div>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={handleCreate}
                className="btn-primary h-10 px-4 rounded-lg text-sm font-medium cursor-pointer"
              >
                Create
              </button>
              <button
                type="button"
                onClick={() => setCreating(false)}
                className="btn-secondary h-10 px-4 rounded-lg text-sm font-medium cursor-pointer"
              >
                Cancel
              </button>
            </div>
          </div>
          <p className="text-xs text-[var(--text-muted)]">
            {KIND_OPTIONS.find((o) => o.value === newKind)?.hint}
          </p>
        </div>
      )}

      {groups.length === 0 && !creating && (
        <div className="surface-card rounded-xl px-4 py-8 text-center space-y-2">
          <div className="text-sm font-medium text-[var(--text-primary)]">
            No groups yet
          </div>
          <div className="text-xs text-[var(--text-secondary)] max-w-sm mx-auto">
            A group bundles servers from any profile. Pick one by hand, let the
            fastest win, or let Lumina keep the group healthy on its own.
          </div>
        </div>
      )}

      <div className="space-y-3">
        {groups.map((view) => {
          const group = view.group;
          const isSelected = group.id === selectedId;
          const activeMember = view.members.find((m) => m.active);
          return (
            <div
              key={group.id}
              className={`surface-card rounded-xl p-4 space-y-3 ${
                isSelected ? "border-[var(--border-strong)]" : ""
              }`}
            >
              <div className="flex flex-wrap items-center justify-between gap-3">
                <button
                  type="button"
                  onClick={() => setSelectedId(isSelected ? null : group.id)}
                  className="min-w-0 flex-1 text-left cursor-pointer"
                >
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="text-base font-medium text-[var(--text-primary)] truncate">
                      {group.name}
                    </span>
                    <span className="text-[11px] px-2 py-0.5 rounded-full bg-[var(--bg-raised)] text-[var(--text-secondary)]">
                      {kindLabel(group.kind)}
                    </span>
                    {view.isActive && (
                      <span className="text-[11px] px-2 py-0.5 rounded-full bg-[var(--positive-soft)] text-[var(--positive)]">
                        active
                      </span>
                    )}
                    {group.auto.enabled && (
                      <span className="text-[11px] px-2 py-0.5 rounded-full bg-[var(--bg-raised)] text-[var(--text-muted)]">
                        auto
                      </span>
                    )}
                  </div>
                  <div className="text-[13px] text-[var(--text-secondary)] mt-0.5 truncate">
                    {view.members.length} server{view.members.length === 1 ? "" : "s"}
                    {activeMember ? ` · active: ${activeMember.name}` : ""}
                    {group.lastSummary ? ` · ${group.lastSummary}` : ""}
                  </div>
                </button>

                <div className="flex items-center gap-2 shrink-0">
                  {view.isActive ? (
                    <button
                      type="button"
                      onClick={() => setActiveGroup(null)}
                      className="btn-secondary h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium cursor-pointer"
                    >
                      <Power className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
                      <span>Stop using</span>
                    </button>
                  ) : (
                    <button
                      type="button"
                      disabled={view.members.length === 0}
                      onClick={() => setActiveGroup(group.id)}
                      className="btn-secondary h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium disabled:opacity-50 cursor-pointer"
                    >
                      <Play className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
                      <span>Use group</span>
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => setSelectedId(isSelected ? null : group.id)}
                    aria-label={isSelected ? "Hide group" : "Show group"}
                    className="w-9 h-9 flex items-center justify-center rounded-lg interactive-hover text-[var(--text-secondary)] cursor-pointer"
                  >
                    {isSelected ? (
                      <ChevronUp className="w-4 h-4" strokeWidth={1.5} aria-hidden="true" />
                    ) : (
                      <ChevronDown className="w-4 h-4" strokeWidth={1.5} aria-hidden="true" />
                    )}
                  </button>
                </div>
              </div>

              {isSelected && selected && (
                <GroupDetail
                  key={selected.group.id}
                  view={selected}
                  connected={connection.status === "connected"}
                  profiles={profiles}
                  testing={testing}
                  onTest={() => handleRun(selected)}
                  onDelete={() => handleDelete(selected)}
                  onUpdate={(patch) => updateGroup(group.id, patch)}
                  onToggleActive={(active) => setActiveGroup(active ? group.id : null)}
                  onSelectMember={(fingerprint) => selectGroupMember(group.id, fingerprint)}
                  onRemoveMember={(fingerprint) => removeGroupMember(group.id, fingerprint)}
                  onMoveMember={(fingerprint, delta) => moveGroupMember(group.id, fingerprint, delta)}
                  onSavePolicy={(policy) => saveGroupPolicy(group.id, policy)}
                  onAddProfile={(profileId) => addProfileToGroup(group.id, profileId)}
                />
              )}
            </div>
          );
        })}
      </div>

      {selected && (
        <div className="surface-card rounded-xl p-4 space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <h2 className="text-sm font-medium text-[var(--text-primary)]">
              Add servers to “{selected.group.name}”
            </h2>
            <button
              type="button"
              onClick={handleAddSelected}
              disabled={picked.length === 0}
              className="btn-primary h-9 px-3.5 rounded-lg text-sm font-medium disabled:opacity-50 cursor-pointer"
            >
              Add selected ({picked.length})
            </button>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <input
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search servers"
              aria-label="Search servers to add"
              className="surface-input flex-1 min-w-[160px] h-10 px-3.5 rounded-lg text-sm placeholder:text-[var(--text-muted)]"
            />
            <Select<string>
              ariaLabel="Profile filter"
              value={profileFilter}
              onChange={setProfileFilter}
              className="w-full sm:w-52"
              options={[
                { value: "", label: "All profiles" },
                ...profiles.map((p) => ({ value: p.id, label: p.name })),
              ]}
            />
          </div>

          {loadingCandidates ? (
            <div className="flex items-center gap-2 text-xs text-[var(--text-muted)]">
              <Loader2 className="w-3.5 h-3.5 animate-spin" strokeWidth={1.5} aria-hidden="true" />
              <span>Loading servers…</span>
            </div>
          ) : addableCandidates.length === 0 ? (
            <div className="text-xs text-[var(--text-muted)]">
              Nothing left to add.
            </div>
          ) : (
            <div className="max-h-64 overflow-y-auto space-y-1 pr-1">
              {addableCandidates.map((candidate) => {
                const key = candidateKey(candidate.profileId, candidate.fingerprint);
                const isPicked = picked.includes(key);
                const lat = latencyTone(candidate.latencyMs);
                return (
                  <label
                    key={key}
                    className="flex items-center gap-3 px-3 py-2 rounded-lg hover:bg-[var(--bg-hover)] cursor-pointer"
                  >
                    <input
                      type="checkbox"
                      checked={isPicked}
                      onChange={(e) =>
                        setPicked((prev) =>
                          e.target.checked
                            ? [...prev, key]
                            : prev.filter((k) => k !== key)
                        )
                      }
                      className="accent-[var(--btn-primary-bg)]"
                    />
                    <span className="text-sm text-[var(--text-primary)] truncate flex-1">
                      {candidate.name}
                    </span>
                    <span className="text-[11px] text-[var(--text-muted)] shrink-0">
                      {candidate.profileName}
                    </span>
                    <span className="text-[11px] text-[var(--text-muted)] tabular-nums shrink-0 w-14 text-right">
                      {candidate.server}:{candidate.port}
                    </span>
                    <span className={`text-[11px] tabular-nums shrink-0 w-14 text-right ${lat.colorClass}`}>
                      {lat.label}
                    </span>
                  </label>
                );
              })}
            </div>
          )}
        </div>
      )}
    </div>
  );
}

interface GroupDetailProps {
  view: GroupView;
  connected: boolean;
  profiles: { id: string; name: string; url?: string | null }[];
  testing: boolean;
  onTest: () => void;
  onDelete: () => void;
  onUpdate: (patch: { name?: string; kind?: GroupKind; enabled?: boolean }) => void;
  onToggleActive: (active: boolean) => void;
  onSelectMember: (fingerprint: string) => void;
  onRemoveMember: (fingerprint: string) => void;
  onMoveMember: (fingerprint: string, delta: number) => void;
  onSavePolicy: (policy: GroupAutoPolicy) => void;
  onAddProfile: (profileId: string) => void;
}

function GroupDetail({
  view,
  connected,
  profiles,
  testing,
  onTest,
  onDelete,
  onUpdate,
  onToggleActive,
  onSelectMember,
  onRemoveMember,
  onMoveMember,
  onSavePolicy,
  onAddProfile,
}: GroupDetailProps) {
  const group = view.group;
  const [policy, setPolicy] = useState<GroupAutoPolicy>(group.auto);
  const [name, setName] = useState(group.name);

  const toggleProfile = (profileId: string) => {
    setPolicy((prev) => ({
      ...prev,
      profileIds: prev.profileIds.includes(profileId)
        ? prev.profileIds.filter((id) => id !== profileId)
        : [...prev.profileIds, profileId],
    }));
  };

  return (
    <div className="space-y-4 border-t border-[var(--border-hairline)] pt-4">
      <div className="flex flex-wrap items-center gap-3">
        <input
          type="text"
          value={name}
          maxLength={80}
          onChange={(e) => setName(e.target.value)}
          onBlur={() => {
            if (name.trim() && name !== group.name) onUpdate({ name: name.trim() });
          }}
          aria-label="Group name"
          className="surface-input h-9 px-3 rounded-lg text-sm max-w-[240px]"
        />
        <div className="w-full sm:w-44">
          <Select<GroupKind>
            ariaLabel="Group type"
            value={group.kind}
            onChange={(kind) => onUpdate({ kind })}
            options={KIND_OPTIONS.map((o) => ({ value: o.value, label: o.label }))}
          />
        </div>
        <button
          type="button"
          onClick={onTest}
          disabled={testing || !group.auto.enabled}
          className="btn-secondary h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium disabled:opacity-50 cursor-pointer"
          title={
            group.auto.enabled
              ? "Update the subscriptions, test every server, then rebuild the group"
              : "Turn auto-management on first"
          }
        >
          {testing ? (
            <Loader2 className="w-3.5 h-3.5 animate-spin" strokeWidth={1.5} aria-hidden="true" />
          ) : (
            <Activity className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
          )}
          <span>Test now</span>
        </button>
        <button
          type="button"
          onClick={onDelete}
          className="btn-secondary h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium text-[var(--negative)] cursor-pointer"
        >
          <Trash2 className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
          <span>Delete</span>
        </button>
      </div>

      <ToggleSwitch
        checked={view.isActive}
        onChange={onToggleActive}
        label="Run the tunnel through this group"
        description="The group picks the server that carries the traffic, and it stays that way after a reconnect."
      />

      {/* Members */}
      <div className="space-y-2">
        <div className="flex items-center justify-between">
          <h3 className="text-sm font-medium text-[var(--text-primary)]">
            Servers ({view.members.length})
          </h3>
        </div>
        {view.members.length === 0 ? (
          <div className="text-xs text-[var(--text-muted)]">
            No servers yet. Add some below.
          </div>
        ) : (
          <div className="surface-card rounded-xl divide-y divide-[var(--border-hairline)] overflow-hidden">
            {view.members.map((member, index) => {
              const lat = latencyTone(member.latencyMs);
              return (
                <div
                  key={`${member.profileId}:${member.fingerprint}`}
                  className="flex items-center gap-3 px-3.5 py-2.5"
                >
                  <span className="text-[11px] text-[var(--text-muted)] tabular-nums w-5 shrink-0">
                    {index + 1}
                  </span>
                  <div className="min-w-0 flex-1">
                    <div className="text-sm text-[var(--text-primary)] truncate flex items-center gap-2">
                      {member.name}
                      {member.active && (
                        <Check
                          className="w-3.5 h-3.5 text-[var(--positive)] shrink-0"
                          strokeWidth={2}
                          aria-hidden="true"
                        />
                      )}
                    </div>
                    <div className="text-[11px] text-[var(--text-muted)] truncate">
                      {member.profileName}
                      {member.server ? ` · ${member.server}:${member.port}` : ""}
                      {member.missing ? " · the subscription replaced it" : ""}
                    </div>
                  </div>
                  {member.missing ? (
                    <button
                      type="button"
                      onClick={() => onRemoveMember(member.fingerprint)}
                      aria-label={`Remove ${member.name}`}
                      className="w-8 h-8 flex items-center justify-center rounded-lg interactive-hover text-[var(--text-muted)] cursor-pointer"
                    >
                      <X className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
                    </button>
                  ) : (
                    <>
                      <span className="shrink-0">
                        <SignalBars latencyMs={member.latencyMs} />
                      </span>
                      <span className={`text-[11px] tabular-nums w-14 text-right shrink-0 ${lat.colorClass}`}>
                        {lat.label}
                      </span>
                      {group.kind === "select" && !member.active && (
                        <button
                          type="button"
                          onClick={() => onSelectMember(member.fingerprint)}
                          className="btn-secondary h-8 px-2.5 rounded-md text-[13px] font-medium cursor-pointer shrink-0"
                        >
                          Use
                        </button>
                      )}
                      <button
                        type="button"
                        onClick={() => onMoveMember(member.fingerprint, -1)}
                        aria-label={`Move ${member.name} up`}
                        className="w-7 h-7 flex items-center justify-center rounded-md interactive-hover text-[var(--text-muted)] cursor-pointer shrink-0"
                      >
                        <ChevronUp className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
                      </button>
                      <button
                        type="button"
                        onClick={() => onMoveMember(member.fingerprint, 1)}
                        aria-label={`Move ${member.name} down`}
                        className="w-7 h-7 flex items-center justify-center rounded-md interactive-hover text-[var(--text-muted)] cursor-pointer shrink-0"
                      >
                        <ChevronDown className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
                      </button>
                      <button
                        type="button"
                        onClick={() => onRemoveMember(member.fingerprint)}
                        aria-label={`Remove ${member.name}`}
                        className="w-7 h-7 flex items-center justify-center rounded-md interactive-hover text-[var(--text-muted)] cursor-pointer shrink-0"
                      >
                        <X className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
                      </button>
                    </>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>

      {/* Auto-management */}
      <div className="surface-card rounded-xl p-4 space-y-3">
        <div className="flex items-center justify-between gap-3">
          <h3 className="text-sm font-medium text-[var(--text-primary)]">
            Auto-management
          </h3>
          {group.lastRunAt && (
            <span className="text-[11px] text-[var(--text-muted)] truncate">
              last run {new Date(group.lastRunAt).toLocaleString()}
            </span>
          )}
        </div>
        <p className="text-xs text-[var(--text-secondary)]">
          The group follows the chosen profiles: it keeps them updated, tests
          their servers, drops the dead ones and holds the healthy servers under
          the latency cap, fastest first.
        </p>

        <ToggleSwitch
          checked={policy.enabled}
          onChange={(enabled) => setPolicy((prev) => ({ ...prev, enabled }))}
          label="Keep this group automatically managed"
        />

        <div className="space-y-1.5">
          <span className="text-xs text-[var(--text-secondary)]">
            Follow these profiles
          </span>
          <div className="flex flex-wrap gap-2">
            {profiles.length === 0 && (
              <span className="text-xs text-[var(--text-muted)]">
                No profiles yet.
              </span>
            )}
            {profiles.map((profile) => {
              const isFollowed = policy.profileIds.includes(profile.id);
              return (
                <button
                  key={profile.id}
                  type="button"
                  aria-pressed={isFollowed}
                  onClick={() => toggleProfile(profile.id)}
                  className={`h-8 px-3 rounded-md text-[13px] transition-colors duration-150 cursor-pointer ${
                    isFollowed
                      ? "surface-raised font-medium text-[var(--text-primary)]"
                      : "text-[var(--text-muted)] interactive-hover hover:text-[var(--text-primary)]"
                  }`}
                >
                  {profile.name}
                </button>
              );
            })}
          </div>
        </div>

        <div className="grid grid-cols-2 sm:grid-cols-4 gap-3">
          <label className="space-y-1">
            <span className="text-[11px] text-[var(--text-secondary)]">
              Update every (hours)
            </span>
            <input
              type="number"
              min={0}
              max={168}
              value={policy.updateHours}
              onChange={(e) =>
                setPolicy((prev) => ({
                  ...prev,
                  updateHours: Number(e.target.value),
                }))
              }
              className="surface-input w-full h-9 px-3 rounded-lg text-sm tabular-nums"
            />
          </label>
          <label className="space-y-1">
            <span className="text-[11px] text-[var(--text-secondary)]">
              Test every (minutes)
            </span>
            <input
              type="number"
              min={5}
              max={1440}
              value={policy.testMinutes}
              onChange={(e) =>
                setPolicy((prev) => ({
                  ...prev,
                  testMinutes: Number(e.target.value),
                }))
              }
              className="surface-input w-full h-9 px-3 rounded-lg text-sm tabular-nums"
            />
          </label>
          <label className="space-y-1">
            <span className="text-[11px] text-[var(--text-secondary)]">
              Max latency (ms, 0 = none)
            </span>
            <input
              type="number"
              min={0}
              max={10000}
              value={policy.maxLatencyMs}
              onChange={(e) =>
                setPolicy((prev) => ({
                  ...prev,
                  maxLatencyMs: Number(e.target.value),
                }))
              }
              className="surface-input w-full h-9 px-3 rounded-lg text-sm tabular-nums"
            />
          </label>
          <label className="space-y-1">
            <span className="text-[11px] text-[var(--text-secondary)]">
              Keep the fastest (0 = all)
            </span>
            <input
              type="number"
              min={0}
              max={500}
              value={policy.maxMembers}
              onChange={(e) =>
                setPolicy((prev) => ({
                  ...prev,
                  maxMembers: Number(e.target.value),
                }))
              }
              className="surface-input w-full h-9 px-3 rounded-lg text-sm tabular-nums"
            />
          </label>
        </div>

        <ToggleSwitch
          checked={policy.removeFailed}
          onChange={(removeFailed) =>
            setPolicy((prev) => ({ ...prev, removeFailed }))
          }
          label="Drop the servers that fail their test"
        />

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => onSavePolicy(policy)}
            className="btn-primary h-9 px-4 rounded-lg text-sm font-medium cursor-pointer"
          >
            Save
          </button>
          <button
            type="button"
            onClick={onTest}
            disabled={testing || !policy.enabled}
            className="btn-secondary h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium disabled:opacity-50 cursor-pointer"
          >
            <RefreshCw
              className={`w-3.5 h-3.5 ${testing ? "animate-spin" : ""}`}
              strokeWidth={1.5}
              aria-hidden="true"
            />
            <span>Run now</span>
          </button>
        </div>

        {group.lastSummary && (
          <div className="text-[11px] text-[var(--text-muted)]">
            {group.lastSummary}
          </div>
        )}
        {!connected && (
          <div className="text-[11px] text-[var(--text-muted)]">
            The tunnel is down: the servers are measured over TCP instead of
            through the core.
          </div>
        )}
      </div>

      {/* Add a whole profile */}
      <div className="flex flex-wrap items-center gap-2">
        <span className="text-xs text-[var(--text-secondary)]">
          Add every server of
        </span>
        {profiles.map((profile) => (
          <button
            key={profile.id}
            type="button"
            onClick={() => onAddProfile(profile.id)}
            className="btn-secondary h-8 px-3 rounded-md text-[13px] font-medium cursor-pointer"
          >
            {profile.name}
          </button>
        ))}
      </div>
    </div>
  );
}
