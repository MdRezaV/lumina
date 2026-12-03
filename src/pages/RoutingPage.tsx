import React, { useState } from "react";
import { Check, Plus, Trash2 } from "lucide-react";
import { ToggleSwitch } from "../components/ToggleSwitch";
import { useLumina } from "../store/useLuminaStore";
import type {
  RegionPreset,
  RouteRule,
  RuleAction,
  RuleMatchType,
} from "../types/lumina";

const REGION_PRESETS: { id: RegionPreset; label: string; desc: string }[] = [
  { id: "bypassLan", label: "Bypass LAN", desc: "Private IPs go direct" },
  { id: "iran", label: "Iran", desc: "Direct .ir and private IPs" },
  { id: "china", label: "China", desc: "Direct .cn and private IPs" },
  { id: "russia", label: "Russia", desc: "Direct .ru, .su, private IPs" },
  { id: "global", label: "Global", desc: "Proxy all traffic" },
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
        <h1 className="text-lg font-medium text-[var(--text-primary)]">
          Routing
        </h1>
        <p className="text-xs text-[var(--text-secondary)]">
          Regional bypass presets and custom domain or IP rules
        </p>
      </div>

      <section className="space-y-2.5">
        <h2 className="text-xs font-medium text-[var(--text-secondary)]">
          Region preset
        </h2>
        <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-5 gap-3">
          {REGION_PRESETS.map((p) => {
            const active = settings.regionPreset === p.id;
            return (
              <button
                key={p.id}
                type="button"
                aria-pressed={active}
                onClick={() => handleRegionChange(p.id)}
                className={`rounded-xl p-4 text-left cursor-pointer transition-colors duration-150 ${
                  active
                    ? "surface-raised border-[var(--border-strong)]"
                    : "surface-card hover:border-[var(--border-strong)]"
                }`}
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[13px] font-medium text-[var(--text-primary)]">
                    {p.label}
                  </span>
                  {active && (
                    <Check
                      className="w-3.5 h-3.5 text-[var(--positive)] shrink-0"
                      strokeWidth={2}
                      aria-hidden="true"
                    />
                  )}
                </div>
                <div className="text-xs text-[var(--text-muted)] mt-1">
                  {p.desc}
                </div>
              </button>
            );
          })}
        </div>
      </section>

      <section className="space-y-3">
        <h2 className="text-xs font-medium text-[var(--text-secondary)]">
          Custom rules
        </h2>

        <form
          onSubmit={handleAddRule}
          className="surface-card rounded-xl p-3 grid grid-cols-1 sm:grid-cols-12 gap-2 items-center"
        >
          <select
            aria-label="Match type"
            value={matchType}
            onChange={(e) => setMatchType(e.target.value as RuleMatchType)}
            className="surface-input sm:col-span-3 h-9 px-3 rounded-lg text-xs"
          >
            <option value="domainSuffix">Domain suffix</option>
            <option value="domain">Exact domain</option>
            <option value="domainKeyword">Domain keyword</option>
            <option value="ipCidr">IP CIDR</option>
            <option value="port">Port</option>
          </select>

          <input
            type="text"
            aria-label="Rule value"
            required
            value={value}
            onChange={(e) => setValue(e.target.value)}
            placeholder=".example.com or 10.0.0.0/8"
            className="surface-input sm:col-span-4 h-9 px-3 rounded-lg text-xs font-mono placeholder:text-[var(--text-muted)]"
          />

          <select
            aria-label="Rule action"
            value={action}
            onChange={(e) => setAction(e.target.value as RuleAction)}
            className="surface-input sm:col-span-2 h-9 px-3 rounded-lg text-xs"
          >
            <option value="direct">Direct</option>
            <option value="proxy">Proxy</option>
            <option value="block">Block</option>
          </select>

          <input
            type="text"
            aria-label="Rule note"
            value={note}
            onChange={(e) => setNote(e.target.value)}
            placeholder="Note (optional)"
            className="surface-input sm:col-span-2 h-9 px-3 rounded-lg text-xs placeholder:text-[var(--text-muted)]"
          />

          <button
            type="submit"
            aria-label="Add rule"
            className="btn-primary sm:col-span-1 h-9 flex items-center justify-center rounded-lg text-xs font-medium cursor-pointer"
          >
            <Plus className="w-4 h-4" strokeWidth={1.5} aria-hidden="true" />
          </button>
        </form>

        <div className="surface-card rounded-xl divide-y divide-[var(--border-hairline)]">
          {rules.length === 0 ? (
            <div className="p-6 text-center text-xs text-[var(--text-muted)]">
              No custom route rules defined
            </div>
          ) : (
            rules.map((rule) => (
              <div
                key={rule.id}
                className="flex items-center justify-between gap-3 px-4 py-3 text-xs"
              >
                <div className="flex items-center gap-3 min-w-0">
                  <ToggleSwitch
                    checked={rule.enabled}
                    onChange={() => toggleRule(rule.id)}
                    label=""
                  />
                  <span className="font-mono text-[var(--text-muted)] shrink-0">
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

                <div className="flex items-center gap-3 shrink-0">
                  <span
                    className={`font-mono text-xs font-medium ${
                      rule.action === "direct"
                        ? "text-[var(--positive)]"
                        : rule.action === "block"
                          ? "text-[var(--negative)]"
                          : "text-[var(--text-secondary)]"
                    }`}
                  >
                    {rule.action}
                  </span>
                  <button
                    type="button"
                    aria-label={`Delete rule ${rule.value}`}
                    onClick={() => deleteRule(rule.id)}
                    className="w-7 h-7 flex items-center justify-center rounded-md interactive-hover text-[var(--text-muted)] hover:text-[var(--negative)] cursor-pointer"
                  >
                    <Trash2 className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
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
