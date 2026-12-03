import { useState } from "react";
import { Check, Copy, Download, FileJson, Loader2, Save } from "lucide-react";
import { api } from "../lib/tauri";
import { useLumina } from "../store/useLuminaStore";
import type { AppSettings, ThemeMode } from "../types/lumina";

export function SettingsPage() {
  const { settings, saveSettings, coreInfo, downloadCore, showToast } =
    useLumina();
  const [draft, setDraft] = useState<AppSettings>(settings);
  const [saving, setSaving] = useState(false);
  const [downloading, setDownloading] = useState(false);
  const [copiedConfig, setCopiedConfig] = useState(false);

  const update = <K extends keyof AppSettings>(key: K, val: AppSettings[K]) => {
    setDraft((prev) => ({ ...prev, [key]: val }));
  };

  const handleSave = async () => {
    setSaving(true);
    try {
      await saveSettings(draft);
      showToast("Settings saved", "success");
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setSaving(false);
    }
  };

  const handleDownloadCore = async () => {
    setDownloading(true);
    try {
      await downloadCore();
    } finally {
      setDownloading(false);
    }
  };

  const handleExportConfig = async () => {
    try {
      const json = await api.exportActiveSingboxConfig();
      await navigator.clipboard.writeText(json);
      setCopiedConfig(true);
      showToast("Active sing-box JSON copied to clipboard", "success");
      setTimeout(() => setCopiedConfig(false), 2000);
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  return (
    <div className="h-full flex flex-col p-6 gap-5 overflow-y-auto">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-lg font-semibold text-[var(--text-primary)]">
            Settings
          </h1>
          <p className="text-xs text-[var(--text-secondary)]">
            Appearance, inbound ports, DNS, TLS tricks, and sing-box core
          </p>
        </div>

        <button
          onClick={handleSave}
          disabled={saving}
          className="flex items-center gap-1.5 px-4 py-2 rounded-xl bg-[var(--accent)] text-white text-xs font-semibold hover:opacity-95 disabled:opacity-60 cursor-pointer"
        >
          {saving ? (
            <Loader2 className="w-3.5 h-3.5 animate-spin" />
          ) : (
            <Save className="w-3.5 h-3.5" />
          )}
          <span>Save Changes</span>
        </button>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4 pb-6">
        {/* General & Appearance */}
        <div className="surface-card rounded-2xl p-4 space-y-4">
          <h2 className="text-sm font-semibold text-[var(--text-primary)]">
            General & Appearance
          </h2>

          <div className="space-y-1.5">
            <label className="text-xs text-[var(--text-secondary)]">
              Theme
            </label>
            <div className="grid grid-cols-4 gap-1.5">
              {(["system", "dark", "black", "light"] as ThemeMode[]).map(
                (t) => (
                  <button
                    key={t}
                    type="button"
                    onClick={() => update("theme", t)}
                    className={`py-2 rounded-xl text-xs font-medium capitalize border cursor-pointer ${
                      draft.theme === t
                        ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]"
                        : "border-[var(--border-subtle)] text-[var(--text-secondary)]"
                    }`}
                  >
                    {t}
                  </button>
                )
              )}
            </div>
          </div>

          <label className="flex items-center justify-between text-xs text-[var(--text-primary)] cursor-pointer">
            <span>Minimize to system tray on close</span>
            <input
              type="checkbox"
              checked={draft.minimizeToTray}
              onChange={(e) => update("minimizeToTray", e.target.checked)}
              className="accent-[var(--accent)]"
            />
          </label>

          <label className="flex items-center justify-between text-xs text-[var(--text-primary)] cursor-pointer">
            <span>Allow LAN connections (bind 0.0.0.0)</span>
            <input
              type="checkbox"
              checked={draft.allowLan}
              onChange={(e) => update("allowLan", e.target.checked)}
              className="accent-[var(--accent)]"
            />
          </label>
        </div>

        {/* Inbound & Ports */}
        <div className="surface-card rounded-2xl p-4 space-y-3.5">
          <h2 className="text-sm font-semibold text-[var(--text-primary)]">
            Inbound Ports
          </h2>

          <div className="grid grid-cols-3 gap-3">
            <div className="space-y-1">
              <label className="text-[11px] text-[var(--text-secondary)]">
                Mixed Port
              </label>
              <input
                type="number"
                value={draft.mixedPort}
                onChange={(e) => update("mixedPort", Number(e.target.value))}
                className="w-full px-3 py-2 rounded-xl bg-[var(--bg-app)] border border-[var(--border-subtle)] text-xs tabular-nums text-[var(--text-primary)]"
              />
            </div>
            <div className="space-y-1">
              <label className="text-[11px] text-[var(--text-secondary)]">
                HTTP Port
              </label>
              <input
                type="number"
                value={draft.httpPort}
                onChange={(e) => update("httpPort", Number(e.target.value))}
                className="w-full px-3 py-2 rounded-xl bg-[var(--bg-app)] border border-[var(--border-subtle)] text-xs tabular-nums text-[var(--text-primary)]"
              />
            </div>
            <div className="space-y-1">
              <label className="text-[11px] text-[var(--text-secondary)]">
                Clash API Port
              </label>
              <input
                type="number"
                value={draft.clashApiPort}
                onChange={(e) =>
                  update("clashApiPort", Number(e.target.value))
                }
                className="w-full px-3 py-2 rounded-xl bg-[var(--bg-app)] border border-[var(--border-subtle)] text-xs tabular-nums text-[var(--text-primary)]"
              />
            </div>
          </div>
        </div>

        {/* DNS & TLS Tricks */}
        <div className="surface-card rounded-2xl p-4 space-y-3.5">
          <h2 className="text-sm font-semibold text-[var(--text-primary)]">
            DNS & TLS Tricks
          </h2>

          <div className="grid grid-cols-2 gap-3">
            <div className="space-y-1">
              <label className="text-[11px] text-[var(--text-secondary)]">
                Remote DNS
              </label>
              <input
                type="text"
                value={draft.remoteDns}
                onChange={(e) => update("remoteDns", e.target.value)}
                className="w-full px-3 py-2 rounded-xl bg-[var(--bg-app)] border border-[var(--border-subtle)] text-xs text-[var(--text-primary)]"
              />
            </div>
            <div className="space-y-1">
              <label className="text-[11px] text-[var(--text-secondary)]">
                Direct DNS
              </label>
              <input
                type="text"
                value={draft.directDns}
                onChange={(e) => update("directDns", e.target.value)}
                className="w-full px-3 py-2 rounded-xl bg-[var(--bg-app)] border border-[var(--border-subtle)] text-xs text-[var(--text-primary)]"
              />
            </div>
          </div>

          <label className="flex items-center justify-between text-xs text-[var(--text-primary)] cursor-pointer">
            <span>Enable TLS Fragment</span>
            <input
              type="checkbox"
              checked={draft.tlsFragment}
              onChange={(e) => update("tlsFragment", e.target.checked)}
              className="accent-[var(--accent)]"
            />
          </label>

          <label className="flex items-center justify-between text-xs text-[var(--text-primary)] cursor-pointer">
            <span>Enable Multiplex (h2mux)</span>
            <input
              type="checkbox"
              checked={draft.enableMux}
              onChange={(e) => update("enableMux", e.target.checked)}
              className="accent-[var(--accent)]"
            />
          </label>
        </div>

        {/* Core Engine */}
        <div className="surface-card rounded-2xl p-4 space-y-3.5">
          <h2 className="text-sm font-semibold text-[var(--text-primary)]">
            sing-box Core Engine
          </h2>

          <div className="rounded-xl bg-[var(--bg-app)] border border-[var(--border-subtle)] p-3 text-xs space-y-1">
            <div className="flex items-center justify-between">
              <span className="text-[var(--text-secondary)]">Status</span>
              <span
                className={
                  coreInfo.installed ? "text-emerald-400 font-medium" : "text-amber-400 font-medium"
                }
              >
                {coreInfo.installed
                  ? `Installed (${coreInfo.version ?? "unknown"})`
                  : "Not installed"}
              </span>
            </div>
            {coreInfo.path && (
              <div className="text-[11px] text-[var(--text-muted)] font-mono truncate">
                {coreInfo.path}
              </div>
            )}
          </div>

          <div className="space-y-1">
            <label className="text-[11px] text-[var(--text-secondary)]">
              Custom sing-box binary path (optional)
            </label>
            <input
              type="text"
              value={draft.customCorePath ?? ""}
              onChange={(e) =>
                update("customCorePath", e.target.value || null)
              }
              placeholder="/usr/bin/sing-box"
              className="w-full px-3 py-2 rounded-xl bg-[var(--bg-app)] border border-[var(--border-subtle)] text-xs font-mono text-[var(--text-primary)]"
            />
          </div>

          <div className="flex flex-wrap gap-2 pt-1">
            <button
              type="button"
              onClick={handleDownloadCore}
              disabled={downloading}
              className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl bg-[var(--accent-soft)] text-[var(--accent)] text-xs font-semibold hover:opacity-90 disabled:opacity-50 cursor-pointer"
            >
              {downloading ? (
                <Loader2 className="w-3.5 h-3.5 animate-spin" />
              ) : (
                <Download className="w-3.5 h-3.5" />
              )}
              <span>{coreInfo.installed ? "Update Core" : "Download Core"}</span>
            </button>

            <button
              type="button"
              onClick={handleExportConfig}
              className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl surface-elevated text-xs font-medium text-[var(--text-primary)] hover:border-[var(--accent)] cursor-pointer"
            >
              {copiedConfig ? (
                <Check className="w-3.5 h-3.5 text-emerald-400" />
              ) : (
                <FileJson className="w-3.5 h-3.5" />
              )}
              <span>Copy sing-box JSON</span>
              <Copy className="w-3 h-3 text-[var(--text-muted)]" />
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
