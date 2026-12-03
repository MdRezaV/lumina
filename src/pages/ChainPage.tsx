import { useState } from "react";
import { ArrowDown, Loader2, RefreshCw } from "lucide-react";
import { Select } from "../components/Select";
import { ToggleSwitch } from "../components/ToggleSwitch";
import { useLumina } from "../store/useLuminaStore";
import type { ChainMode, ChainStatus } from "../types/lumina";

export function ChainPage() {
  const {
    profiles,
    activeProfile,
    settings,
    saveSettings,
    registerWarpAccount,
    showToast,
  } = useLumina();

  const [registering, setRegistering] = useState(false);

  const secondaryProfiles = profiles.filter(
    (p) => p.id !== activeProfile?.id
  );

  const setChainStatus = async (next: ChainStatus) => {
    try {
      await saveSettings({ ...settings, chainStatus: next });
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const handleRegisterWarp = async () => {
    setRegistering(true);
    try {
      await registerWarpAccount();
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setRegistering(false);
    }
  };

  const updateWarpEndpoint = async (host: string, port: number) => {
    if (!settings.warpConfig) return;
    await saveSettings({
      ...settings,
      warpConfig: {
        ...settings.warpConfig,
        endpointHost: host.trim() || "162.159.192.1",
        endpointPort: port || 2408,
      },
    });
  };

  const isExtra = settings.chainStatus === "extraSecurity";
  const isUnblocker = settings.chainStatus === "unblocker";

  const renderWarpControls = () => (
    <div className="pt-3 border-t border-[var(--border-hairline)] space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="space-y-0.5">
          <div className="text-xs font-medium text-[var(--text-primary)]">
            Cloudflare WARP
          </div>
          <div className=" text-xs text-[var(--text-muted)]">
            {settings.warpConfig
              ? `${settings.warpConfig.addressV4} · ${settings.warpConfig.endpointHost}:${settings.warpConfig.endpointPort}`
              : "Not registered"}
          </div>
        </div>
        <button
          type="button"
          onClick={handleRegisterWarp}
          disabled={registering}
          className="btn-secondary h-9 flex items-center gap-2 px-3.5 rounded-lg text-sm font-medium disabled:opacity-50 cursor-pointer"
        >
          {registering ? (
            <Loader2 className="w-3.5 h-3.5 animate-spin" strokeWidth={1.5} aria-hidden="true" />
          ) : (
            <RefreshCw className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
          )}
          <span>{settings.warpConfig ? "Re-register WARP" : "Register free WARP"}</span>
        </button>
      </div>

      {settings.warpConfig && (
        <div className="grid grid-cols-1 sm:grid-cols-3 gap-2">
          <div className="sm:col-span-2 space-y-1">
            <label
              htmlFor="warp-host"
              className="block text-xs text-[var(--text-muted)]"
            >
              Endpoint host
            </label>
            <input
              id="warp-host"
              type="text"
              defaultValue={settings.warpConfig.endpointHost}
              onBlur={(e) =>
                updateWarpEndpoint(
                  e.target.value,
                  settings.warpConfig?.endpointPort ?? 2408
                )
              }
              className="surface-input w-full h-8 px-2.5 rounded-lg text-xs"
            />
          </div>
          <div className="space-y-1">
            <label
              htmlFor="warp-port"
              className="block text-xs text-[var(--text-muted)]"
            >
              Port
            </label>
            <input
              id="warp-port"
              type="number"
              defaultValue={settings.warpConfig.endpointPort}
              onBlur={(e) =>
                updateWarpEndpoint(
                  settings.warpConfig?.endpointHost ?? "162.159.192.1",
                  Number(e.target.value)
                )
              }
              className="surface-input w-full h-8 px-2.5 rounded-lg text-xs tabular-nums"
            />
          </div>
        </div>
      )}
    </div>
  );

  const renderProfileSelector = (
    selectedId: string | null | undefined,
    onSelect: (id: string) => void
  ) => (
    <div className="pt-3 border-t border-[var(--border-hairline)] space-y-1.5">
      <div className="text-xs text-[var(--text-secondary)]">Hop profile</div>
      {secondaryProfiles.length === 0 ? (
        <div className="text-xs text-[var(--text-muted)]">
          Add another profile to use as a chain hop
        </div>
      ) : (
        <Select<string>
          ariaLabel="Hop profile"
          value={selectedId ?? secondaryProfiles[0].id}
          onChange={onSelect}
          options={secondaryProfiles.map((p) => ({
            value: p.id,
            label: `${p.name} (${p.nodes.length} nodes)`,
          }))}
        />
      )}
    </div>
  );

  const renderModeBar = (
    mode: ChainMode,
    onChange: (next: ChainMode) => void
  ) => (
    <div className="grid grid-cols-2 gap-1 p-1 rounded-lg bg-[var(--bg-app)] border border-[var(--border-hairline)]">
      {(
        [
          { id: "warp", label: "WARP" },
          { id: "profile", label: "Profile" },
        ] as const
      ).map((item) => {
        const active = mode === item.id;
        return (
          <button
            key={item.id}
            type="button"
            onClick={() => onChange(item.id)}
            className={`h-7 rounded-md text-xs cursor-pointer ${
              active
                ? "surface-raised font-medium text-[var(--text-primary)]"
                : "text-[var(--text-secondary)] interactive-hover"
            }`}
          >
            {item.label}
          </button>
        );
      })}
    </div>
  );

  return (
    <div className="h-full flex flex-col p-4 sm:p-6 gap-5 overflow-y-auto">
      <div>
        <h1 className="text-2xl font-medium tracking-tight text-[var(--text-primary)]">
          Connection chain
        </h1>
        <p className="text-sm text-[var(--text-secondary)] mt-0.5">
          Route traffic through an extra hop for privacy or censorship unblocking
        </p>
      </div>

      <div className="max-w-2xl space-y-2 pb-6">
        {/* 1. Device */}
        <div className="surface-card rounded-xl px-4 py-3 flex items-center justify-between">
          <span className="text-xs font-medium text-[var(--text-primary)]">
            This device
          </span>
          <span className=" text-xs text-[var(--text-muted)]">
            Local app traffic
          </span>
        </div>

        <div className="flex justify-center py-0.5">
          <ArrowDown
            className="w-4 h-4 text-[var(--text-muted)]"
            strokeWidth={1.5}
            aria-hidden="true"
          />
        </div>

        {/* 2. Proxy Unblocker (Entry hop: Device -> Unblocker -> Main Profile) */}
        <div
          className={`rounded-xl p-4 space-y-3 transition-colors duration-150 ${
            isUnblocker
              ? "surface-raised border-[var(--border-strong)]"
              : "surface-card"
          }`}
        >
          <div className="flex items-start justify-between gap-4">
            <div className="space-y-0.5">
              <div className="flex items-center gap-2">
                <span
                  className={`w-1.5 h-1.5 rounded-full ${
                    isUnblocker ? "bg-[var(--warning)]" : "bg-[var(--text-muted)]"
                  }`}
                  aria-hidden="true"
                />
                <span className="text-sm font-medium text-[var(--text-primary)]">
                  Proxy unblocker
                </span>
              </div>
              <p className="text-sm text-[var(--text-secondary)] mt-0.5">
                Connects through WARP or another profile first to reach a blocked main server
              </p>
            </div>
            <ToggleSwitch
              checked={isUnblocker}
              onChange={(on) => setChainStatus(on ? "unblocker" : "none")}
              label=""
            />
          </div>

          {isUnblocker && (
            <div className="space-y-3">
              {renderModeBar(settings.unblockerMode, (m) =>
                saveSettings({ ...settings, unblockerMode: m })
              )}
              {settings.unblockerMode === "warp"
                ? renderWarpControls()
                : renderProfileSelector(settings.unblockerProfileId, (id) =>
                    saveSettings({ ...settings, unblockerProfileId: id })
                  )}
            </div>
          )}
        </div>

        <div className="flex justify-center py-0.5">
          <ArrowDown
            className="w-4 h-4 text-[var(--text-muted)]"
            strokeWidth={1.5}
            aria-hidden="true"
          />
        </div>

        {/* 3. Main Profile */}
        <div className="surface-card rounded-xl px-4 py-3 flex items-center justify-between">
          <div>
            <div className="text-xs text-[var(--text-muted)]">Main profile</div>
            <div className="text-sm font-medium text-[var(--text-primary)]">
              {activeProfile?.name ?? "None selected"}
            </div>
          </div>
          {activeProfile && (
            <span className=" text-xs text-[var(--text-muted)] tabular-nums">
              {activeProfile.nodes.length} nodes
            </span>
          )}
        </div>

        <div className="flex justify-center py-0.5">
          <ArrowDown
            className="w-4 h-4 text-[var(--text-muted)]"
            strokeWidth={1.5}
            aria-hidden="true"
          />
        </div>

        {/* 4. Extra Security (Exit hop: Main Profile -> Extra Security -> Internet) */}
        <div
          className={`rounded-xl p-4 space-y-3 transition-colors duration-150 ${
            isExtra
              ? "surface-raised border-[var(--border-strong)]"
              : "surface-card"
          }`}
        >
          <div className="flex items-start justify-between gap-4">
            <div className="space-y-0.5">
              <div className="flex items-center gap-2">
                <span
                  className={`w-1.5 h-1.5 rounded-full ${
                    isExtra ? "bg-[var(--positive)]" : "bg-[var(--text-muted)]"
                  }`}
                  aria-hidden="true"
                />
                <span className="text-sm font-medium text-[var(--text-primary)]">
                  Extra security
                </span>
              </div>
              <p className="text-sm text-[var(--text-secondary)] mt-0.5">
                Routes exit traffic through WARP or a second server so the exit IP is masked
              </p>
            </div>
            <ToggleSwitch
              checked={isExtra}
              onChange={(on) => setChainStatus(on ? "extraSecurity" : "none")}
              label=""
            />
          </div>

          {isExtra && (
            <div className="space-y-3">
              {renderModeBar(settings.extraSecurityMode, (m) =>
                saveSettings({ ...settings, extraSecurityMode: m })
              )}
              {settings.extraSecurityMode === "warp"
                ? renderWarpControls()
                : renderProfileSelector(settings.extraSecurityProfileId, (id) =>
                    saveSettings({ ...settings, extraSecurityProfileId: id })
                  )}
            </div>
          )}
        </div>

        <div className="flex justify-center py-0.5">
          <ArrowDown
            className="w-4 h-4 text-[var(--text-muted)]"
            strokeWidth={1.5}
            aria-hidden="true"
          />
        </div>

        {/* 5. Internet */}
        <div className="surface-card rounded-xl px-4 py-3 flex items-center justify-between">
          <span className="text-xs font-medium text-[var(--text-primary)]">
            Internet
          </span>
          <span className=" text-xs text-[var(--text-muted)]">
            Destination
          </span>
        </div>
      </div>
    </div>
  );
}
