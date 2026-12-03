import React, { useState } from "react";
import {
  Check,
  Link2,
  Pencil,
  Plus,
  RefreshCw,
  Trash2,
  X,
} from "lucide-react";
import { formatBytes, formatRemainingDays } from "../lib/format";
import { useLumina } from "../store/useLuminaStore";
import type { Profile } from "../types/lumina";

function formatUpdatedDate(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "Unknown";
  return date.toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function ProfilesPage() {
  const {
    profiles,
    activeProfileId,
    setActiveProfile,
    updateProfileSubscription,
    updateProfileMeta,
    deleteProfile,
    setAddModalOpen,
    showToast,
  } = useLumina();

  const [updatingId, setUpdatingId] = useState<string | null>(null);
  const [editing, setEditing] = useState<Profile | null>(null);
  const [editName, setEditName] = useState("");
  const [editUrl, setEditUrl] = useState("");
  const [savingEdit, setSavingEdit] = useState(false);

  const handleUpdate = async (id: string) => {
    setUpdatingId(id);
    try {
      await updateProfileSubscription(id);
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setUpdatingId(null);
    }
  };

  const openEdit = (profile: Profile) => {
    setEditing(profile);
    setEditName(profile.name);
    setEditUrl(profile.url ?? "");
  };

  const handleSaveEdit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!editing) return;
    setSavingEdit(true);
    try {
      await updateProfileMeta(
        editing.id,
        editName,
        editUrl.trim() ? editUrl.trim() : null
      );
      setEditing(null);
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setSavingEdit(false);
    }
  };

  return (
    <div className="h-full flex flex-col p-4 sm:p-6 gap-5 overflow-y-auto">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-medium tracking-tight text-[var(--text-primary)]">
            Profiles
          </h1>
          <p className="text-sm text-[var(--text-secondary)] mt-0.5">
            Subscription URLs and imported server collections
          </p>
        </div>

        <button
          type="button"
          onClick={() => setAddModalOpen(true)}
          className="btn-primary h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium cursor-pointer"
        >
          <Plus className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
          <span>Add profile</span>
        </button>
      </div>

      {profiles.length === 0 ? (
        <div className="surface-card rounded-xl p-10 text-center space-y-3">
          <div className="text-sm font-medium text-[var(--text-primary)]">
            No profiles yet
          </div>
          <p className="text-xs text-[var(--text-secondary)] max-w-md mx-auto">
            Import a subscription link or paste VLESS, VMess, Trojan, Shadowsocks,
            Hysteria2, or TUIC links
          </p>
          <button
            type="button"
            onClick={() => setAddModalOpen(true)}
            className="btn-primary h-9 inline-flex items-center gap-1.5 px-4 rounded-lg text-xs font-medium cursor-pointer"
          >
            <Plus className="w-4 h-4" strokeWidth={1.5} aria-hidden="true" />
            <span>Add profile</span>
          </button>
        </div>
      ) : (
        <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
          {profiles.map((profile) => {
            const active = profile.id === activeProfileId;
            const sub = profile.subscriptionInfo;
            const used = (sub?.upload ?? 0) + (sub?.download ?? 0);
            const total = sub?.total ?? 0;
            const pct = total > 0 ? Math.min(100, (used / total) * 100) : 0;
            const days = formatRemainingDays(sub?.expire);

            return (
              <div
                key={profile.id}
                role="button"
                tabIndex={0}
                aria-pressed={active}
                onClick={() => setActiveProfile(profile.id)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    setActiveProfile(profile.id);
                  }
                }}
                className={`rounded-xl p-4 space-y-3 cursor-pointer transition-colors duration-150 ${
                  active
                    ? "surface-raised border-[var(--border-strong)]"
                    : "surface-card hover:border-[var(--border-strong)]"
                }`}
              >
                <div className="flex items-start justify-between gap-3">
                  <div className="min-w-0 space-y-1">
                    <div className="flex items-center gap-2">
                      {active && (
                        <Check
                          className="w-3.5 h-3.5 text-[var(--positive)] shrink-0"
                          strokeWidth={2}
                          aria-hidden="true"
                        />
                      )}
                      <span className="text-sm font-medium text-[var(--text-primary)] truncate">
                        {profile.name}
                      </span>
                    </div>
                    <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs text-[var(--text-muted)] tabular-nums">
                      <span>{profile.nodes.length} nodes</span>
                      <span aria-hidden="true">·</span>
                      <span>{formatUpdatedDate(profile.lastUpdated)}</span>
                      {days && (
                        <>
                          <span aria-hidden="true">·</span>
                          <span>{days}</span>
                        </>
                      )}
                    </div>
                    {profile.url && (
                      <div className="flex items-center gap-1.5 text-xs text-[var(--text-muted)] min-w-0">
                        <Link2 className="w-3.5 h-3.5 shrink-0" strokeWidth={1.5} aria-hidden="true" />
                        <span className="truncate min-w-0 flex-1">{profile.url}</span>
                      </div>
                    )}
                  </div>

                  <div className="flex items-center gap-1 shrink-0">
                    {profile.url && (
                      <button
                        type="button"
                        aria-label={`Update ${profile.name}`}
                        title="Update subscription"
                        onClick={(e) => {
                          e.stopPropagation();
                          handleUpdate(profile.id);
                        }}
                        className="w-8 h-8 flex items-center justify-center rounded-lg interactive-hover text-[var(--text-secondary)] cursor-pointer"
                      >
                        <RefreshCw
                          aria-hidden="true"
                          strokeWidth={1.5}
                          className={`w-4 h-4 ${
                            updatingId === profile.id ? "animate-spin" : ""
                          }`}
                        />
                      </button>
                    )}
                    <button
                      type="button"
                      aria-label={`Edit ${profile.name}`}
                      title="Edit profile"
                      onClick={(e) => {
                        e.stopPropagation();
                        openEdit(profile);
                      }}
                      className="w-8 h-8 flex items-center justify-center rounded-lg interactive-hover text-[var(--text-secondary)] cursor-pointer"
                    >
                      <Pencil className="w-4 h-4" strokeWidth={1.5} aria-hidden="true" />
                    </button>
                    <button
                      type="button"
                      aria-label={`Delete ${profile.name}`}
                      title="Delete profile"
                      onClick={(e) => {
                        e.stopPropagation();
                        deleteProfile(profile.id);
                      }}
                      className="w-8 h-8 flex items-center justify-center rounded-lg interactive-hover text-[var(--text-secondary)] hover:text-[var(--negative)] cursor-pointer"
                    >
                      <Trash2 className="w-4 h-4" strokeWidth={1.5} aria-hidden="true" />
                    </button>
                  </div>
                </div>

                {total > 0 && (
                  <div className="space-y-1.5">
                    <div className="h-1 w-full rounded-full bg-[var(--bg-app)] overflow-hidden">
                      <div
                        className="h-full rounded-full bg-[var(--text-primary)]"
                        style={{ width: `${pct}%` }}
                      />
                    </div>
                    <div className="flex justify-between text-xs text-[var(--text-muted)] tabular-nums">
                      <span>
                        {formatBytes(used)} used ({pct.toFixed(0)}%)
                      </span>
                      <span>{formatBytes(total)} total</span>
                    </div>
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}

      {editing && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4"
          onClick={(e) => {
            if (e.target === e.currentTarget) setEditing(null);
          }}
        >
          <div
            role="dialog"
            aria-modal="true"
            aria-labelledby="edit-profile-title"
            className="surface-card w-full max-w-md rounded-2xl overflow-hidden"
          >
            <div className="flex items-center justify-between px-5 py-4 border-b border-[var(--border-hairline)]">
              <h2
                id="edit-profile-title"
                className="text-base font-medium text-[var(--text-primary)]"
              >
                Edit profile
              </h2>
              <button
                type="button"
                aria-label="Close edit dialog"
                onClick={() => setEditing(null)}
                className="p-1.5 rounded-lg text-[var(--text-muted)] interactive-hover cursor-pointer"
              >
                <X className="w-4 h-4" strokeWidth={1.5} aria-hidden="true" />
              </button>
            </div>

            <form onSubmit={handleSaveEdit} className="p-5 space-y-4">
              <div className="space-y-1.5">
                <label
                  htmlFor="edit-profile-name"
                  className="block text-xs font-medium text-[var(--text-secondary)]"
                >
                  Profile name
                </label>
                <input
                  id="edit-profile-name"
                  type="text"
                  required
                  value={editName}
                  onChange={(e) => setEditName(e.target.value)}
                  className="surface-input w-full h-10 px-3.5 rounded-lg text-sm"
                />
              </div>

              <div className="space-y-1.5">
                <label
                  htmlFor="edit-profile-url"
                  className="block text-xs font-medium text-[var(--text-secondary)]"
                >
                  Subscription URL (optional)
                </label>
                <input
                  id="edit-profile-url"
                  type="url"
                  value={editUrl}
                  onChange={(e) => setEditUrl(e.target.value)}
                  placeholder="https://example.com/sub"
                  className="surface-input w-full h-10 px-3.5 rounded-lg text-sm"
                />
              </div>

              <div className="flex justify-end gap-2 pt-2">
                <button
                  type="button"
                  onClick={() => setEditing(null)}
                  className="h-9 px-4 rounded-lg text-xs font-medium text-[var(--text-secondary)] interactive-hover cursor-pointer"
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  disabled={savingEdit}
                  className="btn-primary h-9 px-4 rounded-lg text-xs font-medium disabled:opacity-50 cursor-pointer"
                >
                  {savingEdit ? "Saving" : "Save"}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}
    </div>
  );
}
