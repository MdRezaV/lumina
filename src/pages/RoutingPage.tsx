import React, { useState } from "react";
import { Plus, Shield, Trash2 } from "lucide-react";
import { useLumina } from "../store/useLuminaStore";
import type {
  RegionPreset,
  RouteRule,
  RuleAction,
  RuleMatchType,
} from "../types/lumina";

const REGION_PRESETS: { id: RegionPreset; label: string; desc: string }[] = [
  { id: "bypassLan", label: "Bypass LAN", desc: "Local/private IPs go direct" },
  { id: "iran", label: "Iran", desc: "Direct .ir & private IPs" },
  { id: "china", label: "China", desc: "Direct .cn & private IPs" },
  { id: "russia", label: "Russia", desc: "Direct .ru / .su & private IPs" },
  { id: "global", label: "Global", desc: "Route all traffic via proxy" },
];

export function RoutingPage() {
  const { settings, rules, saveSettings, saveRouteRules, showToast } =
    useLumina();

  const [matchType, setMatchType] = useState<RuleMatchType>("domainSuffix");
  const [value, setValue] = useState("");
  const [action, setAction] = useState<RuleAction>("direct");
  const [note, setNote] = useState("");

  const handleRegionChange = async (preset: RegionPreset) => {
    try {
      await saveSettings({ ...settings, regionPreset: preset });
      showToast(`Region preset set to ${preset}`, "success");
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const handleAddRule = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!value.trim()) return;
    const nextRule: RouteRule = {
      id: crypto.randomUUID(),
      enabled: true,
      matchType,
      value: value.trim(),
      action,
      note: note.trim() || null,
    };
    await saveRouteRules([...rules, nextRule]);
    setValue("");
    setNote("");
    showToast("Route rule added", "success");
  };

  const toggleRule = async (id: string) => {
    await saveRouteRules(
      rules.map((r) => (r.id === id ? { ...r, enabled: !r.enabled } : r))
    );
  };

  const deleteRule = async (id: string) => {
    await saveRouteRules(rules.filter((r) => r.id !== id));
  };

  return (
    <div className="h-full flex flex-col p-6 gap-6 overflow-y-auto">
      <div>
        <h1 className="text-lg font-semibold text-[var(--text-primary)]">
          Routing & Rules
        </h1>
        <p className="text-xs text-[var(--text-secondary)]">
          Choose a regional bypass preset and add custom domain or IP rules
        </p>
      </div>

      <section className="space-y-2.5">
        <div className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
          Region Preset
        </div>
        <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-5 gap-2.5">
          {REGION_PRESETS.map((p) => {
            const active = settings.regionPreset === p.id;
            return (
              <button
                key={p.id}
                onClick={() => handleRegionChange(p.id)}
                className={`surface-card rounded-2xl p-3 text-left transition-all cursor-pointer ${
                  active
                    ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                    : "hover:border-white/20"
                }`}
              >
                <div className="flex items-center gap-1.5 text-xs font-semibold text-[var(--text-primary)]">
                  <Shield className="w-3.5 h-3.5 text-[var(--accent)]" />
                  <span>{p.label}</span>
                </div>
                <div className="text-[11px] text-[var(--text-muted)] mt-1">
                  {p.desc}
                </div>
              </button>
            );
          })}
        </div>
      </section>

      <section className="space-y-3">
        <div className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
          Custom Rules
        </div>

        <form
          onSubmit={handleAddRule}
          className="surface-card rounded-2xl p-3.5 grid grid-cols-1 sm:grid-cols-12 gap-2.5 items-center"
        >
          <select
            value={matchType}
            onChange={(e) => setMatchType(e.target.value as RuleMatchType)}
            className="sm:col-span-3 px-3 py-2 rounded-xl bg-[var(--bg-app)] border border-[var(--border-subtle)] text-xs text-[var(--text-primary)]"
          >
            <option value="domainSuffix">Domain Suffix</option>
            <option value="domain">Exact Domain</option>
            <option value="domainKeyword">Domain Keyword</option>
            <option value="ipCidr">IP CIDR</option>
            <option value="port">Port</option>
          </select>

          <input
            type="text"
            required
            value={value}
            onChange={(e) => setValue(e.target.value)}
            placeholder="e.g. .example.com or 10.0.0.0/8"
            className="sm:col-span-4 px-3 py-2 rounded-xl bg-[var(--bg-app)] border border-[var(--border-subtle)] text-xs text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:border-[var(--accent)]"
          />

          <select
            value={action}
            onChange={(e) => setAction(e.target.value as RuleAction)}
            className="sm:col-span-2 px-3 py-2 rounded-xl bg-[var(--bg-app)] border border-[var(--border-subtle)] text-xs text-[var(--text-primary)]"
          >
            <option value="direct">Direct</option>
            <option value="proxy">Proxy</option>
            <option value="block">Block</option>
          </select>

          <input
            type="text"
            value={note}
            onChange={(e) => setNote(e.target.value)}
            placeholder="Note (optional)"
            className="sm:col-span-2 px-3 py-2 rounded-xl bg-[var(--bg-app)] border border-[var(--border-subtle)] text-xs text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none"
          />

          <button
            type="submit"
            className="sm:col-span-1 flex items-center justify-center py-2 px-3 rounded-xl bg-[var(--accent)] text-white text-xs font-semibold hover:opacity-95 cursor-pointer"
          >
            <Plus className="w-4 h-4" />
          </button>
        </form>

        <div className="surface-card rounded-2xl divide-y divide-[var(--border-subtle)]">
          {rules.length === 0 ? (
            <div className="p-6 text-center text-xs text-[var(--text-muted)]">
              No custom route rules defined.
            </div>
          ) : (
            rules.map((rule) => (
              <div
                key={rule.id}
                className="flex items-center justify-between gap-3 px-4 py-3 text-xs"
              >
                <div className="flex items-center gap-3 min-w-0">
                  <input
                    type="checkbox"
                    checked={rule.enabled}
                    onChange={() => toggleRule(rule.id)}
                    className="rounded accent-[var(--accent)] cursor-pointer"
                  />
                  <span className="px-2 py-0.5 rounded bg-white/5 text-[11px] text-[var(--text-secondary)]">
                    {rule.matchType}
                  </span>
                  <span className="font-mono text-[var(--text-primary)] truncate">
                    {rule.value}
                  </span>
                  {rule.note && (
                    <span className="text-[var(--text-muted)] truncate">
                      ({rule.note})
                    </span>
                  )}
                </div>

                <div className="flex items-center gap-2 shrink-0">
                  <span
                    className={`uppercase text-[10px] font-semibold px-2 py-0.5 rounded-full ${
                      rule.action === "direct"
                        ? "bg-emerald-500/15 text-emerald-400"
                        : rule.action === "block"
                          ? "bg-rose-500/15 text-rose-400"
                          : "bg-indigo-500/15 text-indigo-300"
                    }`}
                  >
                    {rule.action}
                  </span>
                  <button
                    onClick={() => deleteRule(rule.id)}
                    className="p-1.5 rounded-lg hover:bg-rose-500/15 text-[var(--text-muted)] hover:text-rose-400 cursor-pointer"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                </div>
              </div>
            ))
          )}
        </div>
      </section>
    </div>
  );
}
