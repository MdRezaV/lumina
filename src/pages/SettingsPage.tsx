import { useEffect, useMemo, useState } from "react";
import {
  Check,
  Copy,
  Download,
  Eye,
  FileJson,
  Loader2,
  Save,
  X,
} from "lucide-react";
import { ToggleSwitch } from "../components/ToggleSwitch";
import { api } from "../lib/tauri";
import { useLumina } from "../store/useLuminaStore";
import type { AppSettings, ThemeMode } from "../types/lumina";

const THEME_OPTIONS: {
  id: ThemeMode;
  label: string;
  bg: string;
  card: string;
  dot: string;
}[] = [
  { id: "system", label: "System", bg: "#1E293B", card: "#334155", dot: "#5B7CFA" },
  { id: "dark", label: "Dark", bg: "#0B1120", card: "#131B2E", dot: "#5B7CFA" },
  { id: "black", label: "AMOLED", bg: "#000000", card: "#0A0D14", dot: "#22C55E" },
  { id: "light", label: "Light", bg: "#F4F6FA", card: "#FFFFFF", dot: "#3B5BDB" },
];

export function SettingsPage() {
  const {
    settings,
    saveSettings,
    previewTheme,
    coreInfo,
    downloadCore,
    showToast,
  } = useLumina();
  const [draft, setDraft] = useState<AppSettings>(settings);
  const [saving, setSaving] = useState(false);
  const [downloading, setDownloading] = useState(false);
  const [copiedConfig, setCopiedConfig] = useState(false);
  const [previewJson, setPreviewJson] = useState<string | null>(null);

  useEffect(() => {
    setDraft(settings);
  }, [settings]);

  const isDirty = useMemo(
    () => JSON.stringify(draft) !== JSON.stringify(settings),
    [draft, settings]
  );

  const update = <K extends keyof AppSettings>(key: K, val: AppSettings[K]) => {
    setDraft((prev) => ({ ...prev, [key]: val }));
  };

  const handleThemeSelect = (theme: ThemeMode) => {
    update("theme", theme);
    previewTheme(theme);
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

  const handlePreviewConfig = async () => {
    try {
      const json = await api.exportActiveSingboxConfig();
      setPreviewJson(json);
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
          type="button"
          onClick={handleSave}
          disabled={saving || !isDirty}
          className={`flex items-center gap-1.5 px-4 py-2 rounded-xl text-xs font-semibold transition-all cursor-pointer disabled:opacity-50 ${
            isDirty
              ? "bg-[var(--accent)] text-white shadow-sm hover:opacity-95"
              : "surface-card text-[var(--text-secondary)]"
          }`}
        >
          {saving ? (
            <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
          ) : (
            <Save className="w-3.5 h-3.5" aria-hidden="true" />
          )}
          <span>{isDirty ? "Save Changes" : "Saved"}</span>
        </button>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4 pb-6">
        {/* General & Appearance */}
        <div className="surface-card rounded-2xl p-4 space-y-4">
          <h2 className="text-sm font-semibold text-[var(--text-primary)]">
            General & Appearance
          </h2>

          <div className="space-y-2">
            <div className="text-xs font-medium text-[var(--text-secondary)]">
              Theme
            </div>
            <div className="grid grid-cols-4 gap-2">
              {THEME_OPTIONS.map((t) => {
                const active = draft.theme === t.id;
                return (
                  <button
                    key={t.id}
                    type="button"
                    aria-pressed={active}
                    onClick={() => handleThemeSelect(t.id)}
                    className={`p-2 rounded-xl border text-left transition-all cursor-pointer ${
                      active
                        ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                        : "border-[var(--border-subtle)] hover:border-[var(--border-hover)]"
                    }`}
                  >
                    <div
                      className="h-7 w-full rounded-lg border border-black/10 p-1.5 flex items-center justify-between mb-1.5"
                      style={{ backgroundColor: t.bg }}
                      aria-hidden="true"
                    >
                      <span
                        className="w-3.5 h-3.5 rounded-sm"
                        style={{ backgroundColor: t.card }}
                      />
                      <span
                        className="w-2 h-2 rounded-full"
                        style={{ backgroundColor: t.dot }}
                      />
                    </div>
                    <div className="text-[11px] font-semibold text-[var(--text-primary)] text-center">
                      {t.label}
                    </div>
                  </button>
                );
              })}
            </div>
          </div>

          <ToggleSwitch
            checked={draft.minimizeToTray}
            onChange={(val) => update("minimizeToTray", val)}
            label="Minimize to system tray on close"
            description="Keep tunnel running in background when window is closed"
          />

          <ToggleSwitch
            checked={draft.allowLan}
            onChange={(val) => update("allowLan", val)}
            label="Allow LAN connections"
            description="Bind local proxy listeners on 0.0.0.0 instead of 127.0.0.1"
          />
        </div>

        {/* Inbound & Ports */}
        <div className="surface-card rounded-2xl p-4 space-y-3.5">
          <h2 className="text-sm font-semibold text-[var(--text-primary)]">
            Inbound Ports
          </h2>

          <div className="grid grid-cols-3 gap-3">
            <div className="space-y-1">
              <label
                htmlFor="mixed-port"
                className="text-[11px] font-medium text-[var(--text-secondary)]"
              >
                Mixed Port
              </label>
              <input
                id="mixed-port"
                type="number"
                value={draft.mixedPort}
                onChange={(e) => update("mixedPort", Number(e.target.value))}
                className="surface-input w-full px-3 py-2 rounded-xl text-xs tabular-nums focus:outline-none"
              />
            </div>
            <div className="space-y-1">
              <label
                htmlFor="http-port"
                className="text-[11px] font-medium text-[var(--text-secondary)]"
              >
                HTTP Port
              </label>
              <input
                id="http-port"
                type="number"
                value={draft.httpPort}
                onChange={(e) => update("httpPort", Number(e.target.value))}
                className="surface-input w-full px-3 py-2 rounded-xl text-xs tabular-nums focus:outline-none"
              />
            </div>
            <div className="space-y-1">
              <label
                htmlFor="clash-port"
                className="text-[11px] font-medium text-[var(--text-secondary)]"
              >
                Clash API Port
              </label>
              <input
                id="clash-port"
                type="number"
                value={draft.clashApiPort}
                onChange={(e) =>
                  update("clashApiPort", Number(e.target.value))
                }
                className="surface-input w-full px-3 py-2 rounded-xl text-xs tabular-nums focus:outline-none"
              />
            </div>
          </div>
        </div>

        {/* DNS & TLS Tricks */}
        <div className="surface-card rounded-2xl p-4 space-y-4">
          <h2 className="text-sm font-semibold text-[var(--text-primary)]">
            DNS & TLS Tricks
          </h2>

          <div className="grid grid-cols-2 gap-3">
            <div className="space-y-1">
              <label
                htmlFor="remote-dns"
                className="text-[11px] font-medium text-[var(--text-secondary)]"
              >
                Remote DNS
              </label>
              <input
                id="remote-dns"
                type="text"
                value={draft.remoteDns}
                onChange={(e) => update("remoteDns", e.target.value)}
                className="surface-input w-full px-3 py-2 rounded-xl text-xs focus:outline-none"
              />
            </div>
            <div className="space-y-1">
              <label
                htmlFor="direct-dns"
                className="text-[11px] font-medium text-[var(--text-secondary)]"
              >
                Direct DNS
              </label>
              <input
                id="direct-dns"
                type="text"
                value={draft.directDns}
                onChange={(e) => update("directDns", e.target.value)}
                className="surface-input w-full px-3 py-2 rounded-xl text-xs focus:outline-none"
              />
            </div>
          </div>

          <ToggleSwitch
            checked={draft.tlsFragment}
            onChange={(val) => update("tlsFragment", val)}
            label="Enable TLS Fragment"
            description="Split TLS ClientHello packets to bypass SNI inspection"
          />

          <ToggleSwitch
            checked={draft.enableMux}
            onChange={(val) => update("enableMux", val)}
            label="Enable Multiplex (h2mux)"
            description="Multiplex TCP streams over a single proxy connection"
          />
        </div>

        {/* Core Engine */}
        <div className="surface-card rounded-2xl p-4 space-y-3.5">
          <h2 className="text-sm font-semibold text-[var(--text-primary)]">
            sing-box Core Engine
          </h2>

          <div className="rounded-xl surface-elevated p-3 text-xs space-y-1">
            <div className="flex items-center justify-between">
              <span className="text-[var(--text-secondary)]">Status</span>
              <span
                className={
                  coreInfo.installed
                    ? "text-emerald-500 font-semibold"
                    : "text-amber-500 font-semibold"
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
            <label
              htmlFor="custom-core-path"
              className="text-[11px] font-medium text-[var(--text-secondary)]"
            >
              Custom sing-box binary path (optional)
            </label>
            <input
              id="custom-core-path"
              type="text"
              value={draft.customCorePath ?? ""}
              onChange={(e) =>
                update("customCorePath", e.target.value || null)
              }
              placeholder="/usr/bin/sing-box"
              className="surface-input w-full px-3 py-2 rounded-xl text-xs font-mono focus:outline-none"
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
                <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
              ) : (
                <Download className="w-3.5 h-3.5" aria-hidden="true" />
              )}
              <span>{coreInfo.installed ? "Update Core" : "Download Core"}</span>
            </button>

            <button
              type="button"
              onClick={handleExportConfig}
              className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl surface-elevated text-xs font-medium text-[var(--text-primary)] hover:border-[var(--accent)] cursor-pointer"
            >
              {copiedConfig ? (
                <Check className="w-3.5 h-3.5 text-emerald-500" aria-hidden="true" />
              ) : (
                <FileJson className="w-3.5 h-3.5" aria-hidden="true" />
              )}
              <span>Copy JSON</span>
              <Copy className="w-3 h-3 text-[var(--text-muted)]" aria-hidden="true" />
            </button>

            <button
              type="button"
              onClick={handlePreviewConfig}
              className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl surface-elevated text-xs font-medium text-[var(--text-primary)] hover:border-[var(--accent)] cursor-pointer"
            >
              <Eye className="w-3.5 h-3.5" aria-hidden="true" />
              <span>Preview JSON</span>
            </button>
          </div>
        </div>
      </div>

      {previewJson && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 backdrop-blur-sm p-4"
          onClick={(e) => {
            if (e.target === e.currentTarget) setPreviewJson(null);
          }}
        >
          <div
            role="dialog"
            aria-modal="true"
            aria-labelledby="config-preview-title"
            className="surface-card w-full max-w-2xl max-h-[80vh] rounded-2xl shadow-2xl flex flex-col overflow-hidden"
          >
            <div className="flex items-center justify-between px-5 py-3.5 border-b border-[var(--border-subtle)]">
              <h2
                id="config-preview-title"
                className="text-sm font-semibold text-[var(--text-primary)]"
              >
                Generated sing-box Configuration
              </h2>
              <button
                type="button"
                aria-label="Close config preview"
                onClick={() => setPreviewJson(null)}
                className="p-1.5 rounded-lg text-[var(--text-muted)] interactive-hover cursor-pointer"
              >
                <X className="w-4 h-4" aria-hidden="true" />
              </button>
            </div>
            <pre className="flex-1 overflow-auto p-4 text-[11px] font-mono text-[var(--text-primary)] select-text">
              {previewJson}
            </pre>
          </div>
        </div>
      )}
    </div>
  );
}
