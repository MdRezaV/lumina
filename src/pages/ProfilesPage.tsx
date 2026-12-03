import { useState } from "react";
import {
  CheckCircle2,
  Link2,
  Plus,
  RefreshCw,
  Trash2,
} from "lucide-react";
import { formatBytes, formatRemainingDays } from "../lib/format";
import { useLumina } from "../store/useLuminaStore";

export function ProfilesPage() {
  const {
    profiles,
    activeProfileId,
    setActiveProfile,
    updateProfileSubscription,
    deleteProfile,
    setAddModalOpen,
    showToast,
  } = useLumina();

  const [updatingId, setUpdatingId] = useState<string | null>(null);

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

  return (
    <div className="h-full flex flex-col p-6 gap-5 overflow-y-auto">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-lg font-semibold text-[var(--text-primary)]">
            Profiles
          </h1>
          <p className="text-xs text-[var(--text-secondary)]">
            Manage subscription URLs and imported node collections
          </p>
        </div>

        <button
          onClick={() => setAddModalOpen(true)}
          className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl bg-[var(--accent)] text-white text-xs font-semibold hover:opacity-95 cursor-pointer"
        >
          <Plus className="w-4 h-4" />
          <span>Add Profile</span>
        </button>
      </div>

      {profiles.length === 0 ? (
        <div className="surface-card rounded-2xl p-10 text-center space-y-3">
          <div className="text-sm font-semibold text-[var(--text-primary)]">
            No profiles yet
          </div>
          <p className="text-xs text-[var(--text-secondary)] max-w-md mx-auto">
            Add a subscription link or paste VLESS, VMess, Trojan, Shadowsocks,
            Hysteria2, or TUIC links.
          </p>
          <button
            onClick={() => setAddModalOpen(true)}
            className="inline-flex items-center gap-1.5 px-4 py-2 rounded-xl bg-[var(--accent)] text-white text-xs font-semibold cursor-pointer"
          >
            <Plus className="w-4 h-4" />
            <span>Add First Profile</span>
          </button>
        </div>
      ) : (
        <div className="grid grid-cols-1 md:grid-cols-2 gap-3.5">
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
                onClick={() => setActiveProfile(profile.id)}
                className={`surface-card rounded-2xl p-4 space-y-3 transition-all cursor-pointer ${
                  active
                    ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                    : "hover:border-white/20"
                }`}
              >
                <div className="flex items-start justify-between gap-3">
                  <div className="min-w-0 space-y-1">
                    <div className="flex items-center gap-2">
                      {active && (
                        <CheckCircle2 className="w-4 h-4 text-[var(--accent)] shrink-0" />
                      )}
                      <span className="text-sm font-semibold text-[var(--text-primary)] truncate">
                        {profile.name}
                      </span>
                    </div>
                    <div className="flex items-center gap-2 text-[11px] text-[var(--text-muted)]">
                      <span>{profile.nodes.length} nodes</span>
                      {days && (
                        <>
                          <span>•</span>
                          <span>{days}</span>
                        </>
                      )}
                      {profile.url && (
                        <>
                          <span>•</span>
                          <span className="inline-flex items-center gap-1 truncate max-w-[180px]">
                            <Link2 className="w-3 h-3 shrink-0" />
                            <span className="truncate">{profile.url}</span>
                          </span>
                        </>
                      )}
                    </div>
                  </div>

                  <div className="flex items-center gap-1 shrink-0">
                    {profile.url && (
                      <button
                        type="button"
                        title="Update subscription"
                        onClick={(e) => {
                          e.stopPropagation();
                          handleUpdate(profile.id);
                        }}
                        className="p-2 rounded-xl hover:bg-white/10 text-[var(--text-secondary)] cursor-pointer"
                      >
                        <RefreshCw
                          className={`w-4 h-4 ${
                            updatingId === profile.id ? "animate-spin" : ""
                          }`}
                        />
                      </button>
                    )}
                    <button
                      type="button"
                      title="Delete profile"
                      onClick={(e) => {
                        e.stopPropagation();
                        deleteProfile(profile.id);
                      }}
                      className="p-2 rounded-xl hover:bg-rose-500/15 text-[var(--text-secondary)] hover:text-rose-400 cursor-pointer"
                    >
                      <Trash2 className="w-4 h-4" />
                    </button>
                  </div>
                </div>

                {total > 0 && (
                  <div className="space-y-1">
                    <div className="h-1.5 w-full rounded-full bg-white/5 overflow-hidden">
                      <div
                        className="h-full rounded-full bg-gradient-to-r from-indigo-500 to-cyan-400"
                        style={{ width: `${pct}%` }}
                      />
                    </div>
                    <div className="flex justify-between text-[11px] text-[var(--text-muted)] tabular-nums">
                      <span>{formatBytes(used)} used</span>
                      <span>{formatBytes(total)} total</span>
                    </div>
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
