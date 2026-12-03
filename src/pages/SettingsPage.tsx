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
  { id: "system", label: "System", bg: "#19191b", card: "#232325", dot: "#ededed" },
  { id: "dark", label: "Graphite", bg: "#141415", card: "#232325", dot: "#4cc38a" },
  { id: "black", label: "Black", bg: "#000000", card: "#171719", dot: "#4cc38a" },
  { id: "light", label: "Light", bg: "#fafafa", card: "#ffffff", dot: "#171717" },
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
          <h1 className="text-lg font-medium text-[var(--text-primary)]">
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
          className={`h-8 flex items-center gap-1.5 px-3.5 rounded-lg text-xs font-medium disabled:opacity-50 cursor-pointer ${
            isDirty ? "btn-primary" : "btn-secondary text-[var(--text-muted)]"
          }`}
        >
          {saving ? (
            <Loader2 className="w-3.5 h-3.5 animate-spin" strokeWidth={1.5} aria-hidden="true" />
          ) : (
            <Save className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
          )}
          <span>{isDirty ? "Save changes" : "Saved"}</span>
        </button>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4 pb-6">
        {/* General */}
        <div className="surface-card rounded-xl p-5 space-y-4">
          <h2 className="text-sm font-medium text-[var(--text-primary)]">
            General
          </h2>

          <div className="space-y-2">
            <div className="text-xs text-[var(--text-secondary)]">Theme</div>
            <div className="grid grid-cols-4 gap-2">
              {THEME_OPTIONS.map((t) => {
                const active = draft.theme === t.id;
                return (
                  <button
                    key={t.id}
                    type="button"
                    aria-pressed={active}
                    onClick={() => handleThemeSelect(t.id)}
                    className={`p-2 rounded-lg border text-left transition-colors duration-150 cursor-pointer ${
                      active
                        ? "border-[var(--border-strong)] bg-[var(--bg-raised)]"
                        : "border-[var(--border-hairline)] hover:border-[var(--border-strong)]"
                    }`}
                  >
                    <div
                      className="h-7 w-full rounded-md border border-black/10 p-1.5 flex items-center justify-between mb-1.5"
                      style={{ backgroundColor: t.bg }}
                      aria-hidden="true"
                    >
                      <span
                        className="w-3.5 h-3.5 rounded-xs"
                        style={{ backgroundColor: t.card }}
                      />
                      <span
                        className="w-1.5 h-1.5 rounded-full"
                        style={{ backgroundColor: t.dot }}
                      />
                    </div>
                    <div className="text-xs font-medium text-[var(--text-primary)] text-center">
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
            description="Keep tunnel running when window closes"
          />

          <ToggleSwitch
            checked={draft.allowLan}
            onChange={(val) => update("allowLan", val)}
            label="Allow LAN connections"
            description="Bind listeners on 0.0.0.0 instead of 127.0.0.1"
          />
        </div>

        {/* Inbound ports */}
        <div className="surface-card rounded-xl p-5 space-y-4">
          <h2 className="text-sm font-medium text-[var(--text-primary)]">
            Inbound ports
          </h2>

          <div className="grid grid-cols-3 gap-3">
            <div className="space-y-1.5">
              <label
                htmlFor="mixed-port"
                className="block text-xs text-[var(--text-secondary)]"
              >
                Mixed port
              </label>
              <input
                id="mixed-port"
                type="number"
                value={draft.mixedPort}
                onChange={(e) => update("mixedPort", Number(e.target.value))}
                className="surface-input w-full h-9 px-3 rounded-lg text-xs font-mono tabular-nums"
              />
            </div>
            <div className="space-y-1.5">
              <label
                htmlFor="http-port"
                className="block text-xs text-[var(--text-secondary)]"
              >
                HTTP port
              </label>
              <input
                id="http-port"
                type="number"
                value={draft.httpPort}
                onChange={(e) => update("httpPort", Number(e.target.value))}
                className="surface-input w-full h-9 px-3 rounded-lg text-xs font-mono tabular-nums"
              />
            </div>
            <div className="space-y-1.5">
              <label
                htmlFor="clash-port"
                className="block text-xs text-[var(--text-secondary)]"
              >
                Clash API port
              </label>
              <input
                id="clash-port"
                type="number"
                value={draft.clashApiPort}
                onChange={(e) =>
                  update("clashApiPort", Number(e.target.value))
                }
                className="surface-input w-full h-9 px-3 rounded-lg text-xs font-mono tabular-nums"
              />
            </div>
          </div>
        </div>

        {/* DNS and TLS */}
        <div className="surface-card rounded-xl p-5 space-y-4">
          <h2 className="text-sm font-medium text-[var(--text-primary)]">
            DNS and TLS
          </h2>

          <div className="grid grid-cols-2 gap-3">
            <div className="space-y-1.5">
              <label
                htmlFor="remote-dns"
                className="block text-xs text-[var(--text-secondary)]"
              >
                Remote DNS
              </label>
              <input
                id="remote-dns"
                type="text"
                value={draft.remoteDns}
                onChange={(e) => update("remoteDns", e.target.value)}
                className="surface-input w-full h-9 px-3 rounded-lg text-xs font-mono"
              />
            </div>
            <div className="space-y-1.5">
              <label
                htmlFor="direct-dns"
                className="block text-xs text-[var(--text-secondary)]"
              >
                Direct DNS
              </label>
              <input
                id="direct-dns"
                type="text"
                value={draft.directDns}
                onChange={(e) => update("directDns", e.target.value)}
                className="surface-input w-full h-9 px-3 rounded-lg text-xs font-mono"
              />
            </div>
          </div>

          <ToggleSwitch
            checked={draft.allowInsecure}
            onChange={(val) => update("allowInsecure", val)}
            label="Allow insecure"
            description="Skip TLS certificate verification on proxy servers"
          />

          <ToggleSwitch
            checked={draft.tlsFragment}
            onChange={(val) => update("tlsFragment", val)}
            label="TLS fragment"
            description="Split ClientHello packets to bypass SNI inspection"
          />

          <ToggleSwitch
            checked={draft.enableMux}
            onChange={(val) => update("enableMux", val)}
            label="Multiplex (h2mux)"
            description="Multiplex TCP streams over one proxy connection"
          />
        </div>

        {/* Core engine */}
        <div className="surface-card rounded-xl p-5 space-y-4">
          <h2 className="text-sm font-medium text-[var(--text-primary)]">
            Core engine
          </h2>

          <div className="rounded-lg surface-raised p-3 text-xs space-y-1">
            <div className="flex items-center justify-between">
              <span className="text-[var(--text-secondary)]">sing-box</span>
              <span
                className={
                  coreInfo.installed
                    ? "font-mono text-[var(--positive)] font-medium"
                    : "font-mono text-[var(--warning)] font-medium"
                }
              >
                {coreInfo.installed
                  ? coreInfo.version ?? "installed"
                  : "not installed"}
              </span>
            </div>
            {coreInfo.path && (
              <div className="text-xs text-[var(--text-muted)] font-mono truncate">
                {coreInfo.path}
              </div>
            )}
          </div>

          <div className="space-y-1.5">
            <label
              htmlFor="custom-core-path"
              className="block text-xs text-[var(--text-secondary)]"
            >
              Custom binary path (optional)
            </label>
            <input
              id="custom-core-path"
              type="text"
              value={draft.customCorePath ?? ""}
              onChange={(e) =>
                update("customCorePath", e.target.value || null)
              }
              placeholder="/usr/bin/sing-box"
              className="surface-input w-full h-9 px-3 rounded-lg text-xs font-mono"
            />
          </div>

          <div className="flex flex-wrap gap-2 pt-1">
            <button
              type="button"
              onClick={handleDownloadCore}
              disabled={downloading}
              className="btn-primary h-8 flex items-center gap-1.5 px-3 rounded-lg text-xs font-medium disabled:opacity-50 cursor-pointer"
            >
              {downloading ? (
                <Loader2 className="w-3.5 h-3.5 animate-spin" strokeWidth={1.5} aria-hidden="true" />
              ) : (
                <Download className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
              )}
              <span>{coreInfo.installed ? "Update core" : "Download core"}</span>
            </button>

            <button
              type="button"
              onClick={handleExportConfig}
              className="btn-secondary h-8 flex items-center gap-1.5 px-3 rounded-lg text-xs font-medium cursor-pointer"
            >
              {copiedConfig ? (
                <Check
                  className="w-3.5 h-3.5 text-[var(--positive)]"
                  strokeWidth={1.5}
                  aria-hidden="true"
                />
              ) : (
                <FileJson className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
              )}
              <span>Copy JSON</span>
              <Copy className="w-3.5 h-3.5 text-[var(--text-muted)]" strokeWidth={1.5} aria-hidden="true" />
            </button>

            <button
              type="button"
              onClick={handlePreviewConfig}
              className="btn-secondary h-8 flex items-center gap-1.5 px-3 rounded-lg text-xs font-medium cursor-pointer"
            >
              <Eye className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
              <span>Preview JSON</span>
            </button>
          </div>
        </div>
      </div>

      {previewJson && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4"
          onClick={(e) => {
            if (e.target === e.currentTarget) setPreviewJson(null);
          }}
        >
          <div
            role="dialog"
            aria-modal="true"
            aria-labelledby="config-preview-title"
            className="surface-card w-full max-w-2xl max-h-[80vh] rounded-2xl flex flex-col overflow-hidden"
          >
            <div className="flex items-center justify-between px-5 py-3.5 border-b border-[var(--border-hairline)]">
              <h2
                id="config-preview-title"
                className="text-sm font-medium text-[var(--text-primary)]"
              >
                sing-box configuration
              </h2>
              <button
                type="button"
                aria-label="Close config preview"
                onClick={() => setPreviewJson(null)}
                className="p-1.5 rounded-lg text-[var(--text-muted)] interactive-hover cursor-pointer"
              >
                <X className="w-4 h-4" strokeWidth={1.5} aria-hidden="true" />
              </button>
            </div>
            <pre className="flex-1 overflow-auto p-4 text-xs font-mono text-[var(--text-primary)] select-text">
              {previewJson}
            </pre>
          </div>
        </div>
      )}
    </div>
  );
}
