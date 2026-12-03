import { useEffect, useMemo, useState } from "react";
import {
  Check,
  Copy,
  Download,
  Eye,
  FileJson,
  KeyRound,
  Loader2,
  LogOut,
  Play,
  Power,
  RotateCw,
  Save,
  Server,
  ShieldCheck,
  Square,
  X,
} from "lucide-react";
import { ToggleSwitch } from "../components/ToggleSwitch";
import { Select } from "../components/Select";
import { api, localService } from "../lib/tauri";
import { useLumina } from "../store/useLuminaStore";
import type { AppSettings, CoreType, ProxySortBy, ThemeMode } from "../types/lumina";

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
    authStatus,
    serviceStatus,
    serverUrl,
    updateServerUrl,
    toggleStartOnBoot,
    startLocalService,
    stopLocalService,
    restartLocalService,
    setAuthPassword,
    changeAuthPassword,
    disableAuth,
    logout,
  } = useLumina();
  const [draft, setDraft] = useState<AppSettings>(settings);
  const [saving, setSaving] = useState(false);
  const [downloadingCore, setDownloadingCore] = useState<CoreType | null>(null);
  const [copiedConfig, setCopiedConfig] = useState(false);
  const [previewJson, setPreviewJson] = useState<string | null>(null);
  const [serverInput, setServerInput] = useState(serverUrl);
  const [authUsername, setAuthUsername] = useState(authStatus?.username || "admin");
  const [newPassword, setNewPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [currentPassword, setCurrentPassword] = useState("");
  const [disablePassword, setDisablePassword] = useState("");
  const [authBusy, setAuthBusy] = useState(false);

  useEffect(() => {
    setDraft(settings);
  }, [settings]);

  useEffect(() => {
    setServerInput(serverUrl);
  }, [serverUrl]);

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

  const handleDownloadCore = async (coreType: CoreType) => {
    setDownloadingCore(coreType);
    try {
      await downloadCore(coreType);
    } finally {
      setDownloadingCore(null);
    }
  };

  const handleExportConfig = async () => {
    try {
      const json = await api.exportActiveSingboxConfig();
      await navigator.clipboard.writeText(json);
      setCopiedConfig(true);
      const label = draft.coreType === "xray" ? "Xray" : "sing-box";
      showToast(`Active ${label} JSON copied to clipboard`, "success");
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
    <div className="h-full flex flex-col p-4 sm:p-6 gap-5 overflow-y-auto">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-medium tracking-tight text-[var(--text-primary)]">
            Settings
          </h1>
          <p className="text-sm text-[var(--text-secondary)] mt-0.5">
            Appearance, inbound ports, DNS, TLS tricks, and proxy core
          </p>
        </div>

        <button
          type="button"
          onClick={handleSave}
          disabled={saving || !isDirty}
          className={`h-9 flex items-center gap-2 px-4 rounded-lg text-sm font-medium disabled:opacity-50 cursor-pointer ${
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
          <h2 className="text-base font-medium text-[var(--text-primary)]">
            General
          </h2>

          <div className="space-y-2">
            <div className="text-xs text-[var(--text-secondary)]">Theme</div>
            <div className="grid grid-cols-2 sm:grid-cols-4 gap-2">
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
            description="Keep UI running in tray when window closes"
          />

          <ToggleSwitch
            checked={draft.autoConnect}
            onChange={(val) => update("autoConnect", val)}
            label="Auto-connect on service startup"
            description="Automatically start the active tunnel when luminad boots. A connection that was left open is restored either way."
          />

          <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-2 pt-1">
            <div>
              <div className="text-sm font-medium text-[var(--text-primary)]">
                Default proxy sort
              </div>
              <div className="text-xs text-[var(--text-muted)]">
                Saved sort order for the Proxies list
              </div>
            </div>
            <Select<ProxySortBy>
              ariaLabel="Default proxy sort"
              value={draft.proxySortBy}
              onChange={(val) => update("proxySortBy", val)}
              className="w-full sm:w-44"
              options={[
                { value: "default", label: "Default" },
                { value: "latency", label: "Latency" },
                { value: "speed", label: "Speed" },
                { value: "name", label: "Name" },
              ]}
            />
          </div>
        </div>

        {/* Inbound ports & proxy listener */}
        <div className="surface-card rounded-xl p-5 space-y-4">
          <h2 className="text-base font-medium text-[var(--text-primary)]">
            Inbound ports &amp; listener
          </h2>

          <ToggleSwitch
            checked={draft.allowLan}
            onChange={(val) => update("allowLan", val)}
            label="Listen on host (LAN)"
            description="Disabled by default (127.0.0.1 only). Enable to expose V2Ray/sing-box proxy ports on a host interface."
          />

          {draft.allowLan && (
            <div className="space-y-1.5">
              <label
                htmlFor="proxy-listen-host"
                className="block text-xs text-[var(--text-secondary)]"
              >
                Listen host address
              </label>
              <input
                id="proxy-listen-host"
                type="text"
                value={draft.proxyListenHost}
                onChange={(e) => update("proxyListenHost", e.target.value)}
                placeholder="0.0.0.0"
                className="surface-input w-full h-10 px-3.5 rounded-lg text-sm font-mono"
              />
            </div>
          )}

          <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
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
                className="surface-input w-full h-10 px-3.5 rounded-lg text-sm tabular-nums"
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
                className="surface-input w-full h-10 px-3.5 rounded-lg text-sm tabular-nums"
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
                className="surface-input w-full h-10 px-3.5 rounded-lg text-sm tabular-nums"
              />
            </div>
          </div>
        </div>

        {/* DNS and TLS */}
        <div className="surface-card rounded-xl p-5 space-y-4">
          <h2 className="text-base font-medium text-[var(--text-primary)]">
            DNS and TLS
          </h2>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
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
                className="surface-input w-full h-10 px-3.5 rounded-lg text-sm"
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
                className="surface-input w-full h-10 px-3.5 rounded-lg text-sm"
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
          <h2 className="text-base font-medium text-[var(--text-primary)]">
            Core engine
          </h2>

          <div className="space-y-2">
            <div className="text-xs text-[var(--text-secondary)]">
              Active proxy core
            </div>
            <div className="grid grid-cols-2 gap-2">
              {(
                [
                  {
                    id: "singBox" as CoreType,
                    label: "sing-box",
                    desc: "All protocols + Clash API",
                  },
                  {
                    id: "xray" as CoreType,
                    label: "Xray-core",
                    desc: "XTLS, Reality, XHTTP",
                  },
                ] as const
              ).map((c) => {
                const active = draft.coreType === c.id;
                return (
                  <button
                    key={c.id}
                    type="button"
                    aria-pressed={active}
                    onClick={() => update("coreType", c.id)}
                    className={`p-3 rounded-lg border text-left transition-colors duration-150 cursor-pointer ${
                      active
                        ? "border-[var(--border-strong)] bg-[var(--bg-raised)]"
                        : "border-[var(--border-hairline)] hover:border-[var(--border-strong)]"
                    }`}
                  >
                    <div className="text-sm font-medium text-[var(--text-primary)]">
                      {c.label}
                    </div>
                    <div className="text-xs text-[var(--text-muted)] mt-0.5">
                      {c.desc}
                    </div>
                  </button>
                );
              })}
            </div>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
            {(
              [
                {
                  id: "singBox" as CoreType,
                  label: "sing-box",
                  info: coreInfo.singbox,
                },
                {
                  id: "xray" as CoreType,
                  label: "xray",
                  info: coreInfo.xray,
                },
              ] as const
            ).map((item) => (
              <div
                key={item.id}
                className="rounded-lg surface-raised p-3 text-xs space-y-2"
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="font-medium text-[var(--text-primary)]">
                    {item.label}
                  </span>
                  <span
                    className={
                      item.info?.installed
                        ? "text-[var(--positive)] font-medium"
                        : "text-[var(--warning)] font-medium"
                    }
                  >
                    {item.info?.installed
                      ? item.info.version ?? "installed"
                      : "not installed"}
                  </span>
                </div>
                {item.info?.path && (
                  <div className="text-[11px] text-[var(--text-muted)] truncate">
                    {item.info.path}
                  </div>
                )}
                <button
                  type="button"
                  onClick={() => handleDownloadCore(item.id)}
                  disabled={downloadingCore !== null}
                  className="btn-secondary w-full h-8 flex items-center justify-center gap-1.5 px-3 rounded-lg text-xs font-medium disabled:opacity-50 cursor-pointer"
                >
                  {downloadingCore === item.id ? (
                    <Loader2 className="w-3.5 h-3.5 animate-spin" strokeWidth={1.5} aria-hidden="true" />
                  ) : (
                    <Download className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
                  )}
                  <span>
                    {item.info?.installed ? `Update ${item.label}` : `Download ${item.label}`}
                  </span>
                </button>
              </div>
            ))}
          </div>

          <div className="space-y-1.5">
            <label
              htmlFor="custom-core-path"
              className="block text-xs text-[var(--text-secondary)]"
            >
              Custom {draft.coreType === "xray" ? "xray" : "sing-box"} binary path (optional)
            </label>
            <input
              id="custom-core-path"
              type="text"
              value={
                draft.coreType === "xray"
                  ? draft.customXrayPath ?? ""
                  : draft.customCorePath ?? ""
              }
              onChange={(e) =>
                update(
                  draft.coreType === "xray" ? "customXrayPath" : "customCorePath",
                  e.target.value || null
                )
              }
              placeholder={
                draft.coreType === "xray" ? "/usr/bin/xray" : "/usr/bin/sing-box"
              }
              className="surface-input w-full h-10 px-3.5 rounded-lg text-sm"
            />
          </div>

          <div className="flex flex-wrap gap-2 pt-1">
            <button
              type="button"
              onClick={handleExportConfig}
              className="btn-secondary h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium cursor-pointer"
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
              className="btn-secondary h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium cursor-pointer"
            >
              <Eye className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
              <span>Preview JSON</span>
            </button>
          </div>
        </div>

        {/* Service & boot */}
        <div className="surface-card rounded-xl p-5 space-y-4">
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2">
              <Server className="w-4 h-4 text-[var(--text-secondary)]" strokeWidth={1.5} />
              <h2 className="text-base font-medium text-[var(--text-primary)]">
                Service &amp; boot
              </h2>
            </div>
            {serviceStatus && (
              <span
                className={`text-xs font-medium px-2.5 py-0.5 rounded-full border ${
                  serviceStatus.active
                    ? "border-[var(--positive)]/40 text-[var(--positive)] bg-[var(--positive)]/10"
                    : "border-[var(--border-hairline)] text-[var(--text-secondary)]"
                }`}
              >
                {serviceStatus.active ? "Running" : "Stopped"}
              </span>
            )}
          </div>

          <ToggleSwitch
            checked={serviceStatus?.enabled ?? false}
            onChange={toggleStartOnBoot}
            label="Start service on boot"
            description="Runs luminad.service in the background on login without launching the UI."
          />

          {localService.isAvailable() && (
            <div className="flex flex-wrap gap-2">
              <button
                type="button"
                onClick={startLocalService}
                className="btn-secondary h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium cursor-pointer"
              >
                <Play className="w-3.5 h-3.5" strokeWidth={1.5} />
                <span>Start service</span>
              </button>
              <button
                type="button"
                onClick={restartLocalService}
                className="btn-secondary h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium cursor-pointer"
              >
                <RotateCw className="w-3.5 h-3.5" strokeWidth={1.5} />
                <span>Restart</span>
              </button>
              <button
                type="button"
                onClick={stopLocalService}
                className="btn-secondary h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium cursor-pointer"
              >
                <Square className="w-3.5 h-3.5" strokeWidth={1.5} />
                <span>Stop</span>
              </button>
            </div>
          )}

          <div className="space-y-1.5">
            <label
              htmlFor="service-url"
              className="block text-xs text-[var(--text-secondary)]"
            >
              Service endpoint URL
            </label>
            <div className="flex flex-col sm:flex-row gap-2">
              <input
                id="service-url"
                type="url"
                value={serverInput}
                onChange={(e) => setServerInput(e.target.value)}
                placeholder="http://127.0.0.1:17420"
                className="surface-input flex-1 h-10 px-3.5 rounded-lg text-sm font-mono"
              />
              <button
                type="button"
                onClick={() => updateServerUrl(serverInput)}
                className="btn-secondary h-10 px-4 rounded-lg text-sm font-medium cursor-pointer"
              >
                Reconnect
              </button>
            </div>
          </div>
        </div>

        {/* Security & login */}
        <div className="surface-card rounded-xl p-5 space-y-4">
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2">
              <ShieldCheck className="w-4 h-4 text-[var(--text-secondary)]" strokeWidth={1.5} />
              <h2 className="text-base font-medium text-[var(--text-primary)]">
                Security &amp; login
              </h2>
            </div>
            {authStatus?.enabled && (
              <button
                type="button"
                onClick={logout}
                className="btn-secondary h-8 flex items-center gap-1.5 px-3 rounded-lg text-xs font-medium cursor-pointer"
              >
                <LogOut className="w-3.5 h-3.5" strokeWidth={1.5} />
                <span>Sign out</span>
              </button>
            )}
          </div>

          {!authStatus?.enabled ? (
            <div className="space-y-3">
              <p className="text-xs text-[var(--text-secondary)]">
                Protect remote or server deployments with a password (PBKDF2-SHA256 + brute-force lockout).
              </p>
              <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
                <input
                  type="text"
                  value={authUsername}
                  onChange={(e) => setAuthUsername(e.target.value)}
                  placeholder="Username"
                  className="surface-input h-10 px-3.5 rounded-lg text-sm"
                />
                <input
                  type="password"
                  value={newPassword}
                  onChange={(e) => setNewPassword(e.target.value)}
                  placeholder="New password (min 6 chars)"
                  className="surface-input h-10 px-3.5 rounded-lg text-sm"
                />
                <input
                  type="password"
                  value={confirmPassword}
                  onChange={(e) => setConfirmPassword(e.target.value)}
                  placeholder="Confirm password"
                  className="surface-input h-10 px-3.5 rounded-lg text-sm"
                />
              </div>
              <button
                type="button"
                disabled={authBusy}
                onClick={async () => {
                  if (newPassword.length < 6) {
                    showToast("Password must be at least 6 characters", "error");
                    return;
                  }
                  if (newPassword !== confirmPassword) {
                    showToast("Passwords do not match", "error");
                    return;
                  }
                  setAuthBusy(true);
                  try {
                    await setAuthPassword(authUsername.trim() || "admin", newPassword);
                    setNewPassword("");
                    setConfirmPassword("");
                  } catch (err) {
                    showToast(err instanceof Error ? err.message : String(err), "error");
                  } finally {
                    setAuthBusy(false);
                  }
                }}
                className="btn-primary h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium disabled:opacity-50 cursor-pointer"
              >
                <KeyRound className="w-3.5 h-3.5" strokeWidth={1.5} />
                <span>Enable login protection</span>
              </button>
            </div>
          ) : (
            <div className="space-y-4">
              <div className="text-xs text-[var(--text-secondary)]">
                Signed in as{" "}
                <span className="font-mono text-[var(--text-primary)]">
                  {authStatus.username ?? "admin"}
                </span>
                . Login protection is active.
              </div>

              <div className="space-y-2.5 pt-2 border-t border-[var(--border-hairline)]">
                <div className="text-xs font-medium text-[var(--text-primary)]">
                  Change password
                </div>
                <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
                  <input
                    type="password"
                    value={currentPassword}
                    onChange={(e) => setCurrentPassword(e.target.value)}
                    placeholder="Current password"
                    className="surface-input h-10 px-3.5 rounded-lg text-sm"
                  />
                  <input
                    type="password"
                    value={newPassword}
                    onChange={(e) => setNewPassword(e.target.value)}
                    placeholder="New password"
                    className="surface-input h-10 px-3.5 rounded-lg text-sm"
                  />
                  <input
                    type="password"
                    value={confirmPassword}
                    onChange={(e) => setConfirmPassword(e.target.value)}
                    placeholder="Confirm new password"
                    className="surface-input h-10 px-3.5 rounded-lg text-sm"
                  />
                </div>
                <button
                  type="button"
                  disabled={authBusy}
                  onClick={async () => {
                    if (newPassword.length < 6) {
                      showToast("New password must be at least 6 characters", "error");
                      return;
                    }
                    if (newPassword !== confirmPassword) {
                      showToast("New passwords do not match", "error");
                      return;
                    }
                    setAuthBusy(true);
                    try {
                      await changeAuthPassword(currentPassword, newPassword);
                      setCurrentPassword("");
                      setNewPassword("");
                      setConfirmPassword("");
                    } catch (err) {
                      showToast(err instanceof Error ? err.message : String(err), "error");
                    } finally {
                      setAuthBusy(false);
                    }
                  }}
                  className="btn-secondary h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium disabled:opacity-50 cursor-pointer"
                >
                  <KeyRound className="w-3.5 h-3.5" strokeWidth={1.5} />
                  <span>Update password</span>
                </button>
              </div>

              <div className="space-y-2.5 pt-2 border-t border-[var(--border-hairline)]">
                <div className="text-xs font-medium text-[var(--text-primary)]">
                  Disable login protection
                </div>
                <div className="flex flex-col sm:flex-row gap-2">
                  <input
                    type="password"
                    value={disablePassword}
                    onChange={(e) => setDisablePassword(e.target.value)}
                    placeholder="Enter current password to disable"
                    className="surface-input flex-1 h-10 px-3.5 rounded-lg text-sm"
                  />
                  <button
                    type="button"
                    disabled={authBusy || !disablePassword}
                    onClick={async () => {
                      setAuthBusy(true);
                      try {
                        await disableAuth(disablePassword);
                        setDisablePassword("");
                      } catch (err) {
                        showToast(err instanceof Error ? err.message : String(err), "error");
                      } finally {
                        setAuthBusy(false);
                      }
                    }}
                    className="btn-secondary h-10 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium disabled:opacity-50 cursor-pointer"
                  >
                    <Power className="w-3.5 h-3.5" strokeWidth={1.5} />
                    <span>Disable</span>
                  </button>
                </div>
              </div>
            </div>
          )}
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
                {draft.coreType === "xray" ? "Xray" : "sing-box"} configuration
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
