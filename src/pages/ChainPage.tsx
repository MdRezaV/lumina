import { useEffect, useState } from "react"
import { ChevronDown, Loader2, RefreshCw } from "lucide-react"
import { PageBody, PageHeader } from "../components/PageHeader"
import { SetupPicker } from "../components/SetupPicker"
import { Button } from "../components/ui/button"
import { Card, CardContent } from "@/components/ui/card"
import { Field, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { SelectField } from "@/components/SelectField"
import { Switch } from "@/components/ui/switch"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { loadUiState, saveUiState } from "../lib/uiState";
import { useLumina } from "../store/useLuminaStore";
import type { ChainMode, ChainStatus } from "../types/lumina";

function Connector() {
  return (
    <div
      className="relative flex h-9 items-center justify-center"
      aria-hidden="true"
    >
      <span className="absolute inset-y-2 w-px bg-hairline" />
      <span className="relative grid size-5 place-items-center rounded-full border border-hairline bg-canvas text-muted-foreground">
        <ChevronDown className="size-3" strokeWidth={1.75} />
      </span>
    </div>
  );
}

export function ChainPage() {
  const {
    profiles,
    activeProfile,
    groups,
    setups,
    defaultSetup,
    settings,
    saveSettings,
    updateSetup,
    registerWarpAccount,
    showToast,
  } = useLumina();

  const [setupId, setSetupId] = useState<string | null>(() =>
    loadUiState("chain.setup")
  );
  const [registering, setRegistering] = useState(false);

  // The chain belongs to a setup. The default one comes first.
  useEffect(() => {
    if (setupId && setups.some((s) => s.id === setupId)) return;
    setSetupId(defaultSetup?.id ?? setups[0]?.id ?? null);
  }, [setups, defaultSetup, setupId]);

  // The setup this page is about is remembered.
  useEffect(() => {
    saveUiState("chain.setup", setupId);
  }, [setupId]);

  const setup = setups.find((s) => s.id === setupId) ?? null;
  const chain = setup?.chain ?? null;

  // The main profile is the one the setup itself runs.
  const mainProfile =
    profiles.find((p) => p.id === setup?.profileId) ?? activeProfile;
  const secondaryProfiles = profiles.filter((p) => p.id !== mainProfile?.id);
  const hopGroups = groups.filter(
    (g) => g.group.enabled && g.group.id !== setup?.groupId,
  );
  const hopOptions = [
    ...secondaryProfiles.map((p) => ({
      value: p.id,
      label: `${p.name} (${p.nodes.length} servers)`,
    })),
    ...hopGroups.map((g) => ({
      value: `group:${g.group.id}`,
      label: `${g.group.name} (Group · ${g.servers.length} servers)`,
    })),
  ];

  const saveChain = async (
    patch: Partial<NonNullable<typeof chain>>,
  ) => {
    if (!setup || !chain) return;
    try {
      await updateSetup({ ...setup, chain: { ...chain, ...patch } });
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const setChainStatus = async (next: ChainStatus) => {
    await saveChain({ status: next });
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

  const isExtra = chain?.status === "extraSecurity";
  const isUnblocker = chain?.status === "unblocker";

  const renderWarpControls = () => (
    <div className="flex flex-col gap-3 border-t border-hairline pt-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="min-w-0">
          <div className="text-[13px] font-medium">Cloudflare WARP</div>
          <div className="truncate font-mono text-[11px] text-muted-foreground">
            {settings.warpConfig
              ? `${settings.warpConfig.addressV4} · ${settings.warpConfig.endpointHost}:${settings.warpConfig.endpointPort}`
              : "Not registered"}
          </div>
        </div>
        <Button
          type="button"
          variant="outline"
          size="sm"
          onClick={handleRegisterWarp}
          disabled={registering}
        >
          {registering ? (
            <Loader2 className="animate-spin" data-icon="inline-start" />
          ) : (
            <RefreshCw data-icon="inline-start" />
          )}
          {settings.warpConfig ? "Re-register" : "Register free WARP"}
        </Button>
      </div>

      {settings.warpConfig && (
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
          <Field className="sm:col-span-2">
            <FieldLabel htmlFor="warp-host">Endpoint host</FieldLabel>
            <Input
              id="warp-host"
              type="text"
              defaultValue={settings.warpConfig.endpointHost}
              onBlur={(e) =>
                updateWarpEndpoint(
                  e.target.value,
                  settings.warpConfig?.endpointPort ?? 2408,
                )
              }
              className="font-mono text-xs"
            />
          </Field>
          <Field>
            <FieldLabel htmlFor="warp-port">Port</FieldLabel>
            <Input
              id="warp-port"
              type="number"
              defaultValue={settings.warpConfig.endpointPort}
              onBlur={(e) =>
                updateWarpEndpoint(
                  settings.warpConfig?.endpointHost ?? "162.159.192.1",
                  Number(e.target.value),
                )
              }
              className="font-mono text-xs tabular-nums"
            />
          </Field>
        </div>
      )}
    </div>
  );

  const renderProfileSelector = (
    selectedId: string | null | undefined,
    onSelect: (id: string) => void,
  ) => {
    const resolvedValue =
      selectedId && hopOptions.some((o) => o.value === selectedId)
        ? selectedId
        : hopOptions[0]?.value;

    return (
      <div className="flex flex-col gap-1.5 border-t border-hairline pt-4">
        <FieldLabel htmlFor="hop-profile">Hop profile</FieldLabel>
        {hopOptions.length === 0 ? (
          <p className="text-[13px] text-muted-foreground">
            Add a second profile or a group to use it as a chain hop.
          </p>
        ) : (
          <SelectField
            value={resolvedValue!}
            onValueChange={onSelect}
            options={hopOptions}
            id="hop-profile"
            className="w-full"
          />
        )}
      </div>
    );
  };

  const renderModeBar = (
    mode: ChainMode,
    onChange: (next: ChainMode) => void,
  ) => (
    <ToggleGroup
      type="single"
      variant="outline"
      value={mode}
      onValueChange={(v) => v && onChange(v as ChainMode)}
      className="w-full [&>*]:flex-1"
    >
      <ToggleGroupItem value="warp" className="h-8 text-[13px]">
        WARP
      </ToggleGroupItem>
      <ToggleGroupItem value="profile" className="h-8 text-[13px]">
        Profile
      </ToggleGroupItem>
    </ToggleGroup>
  );

  return (
    <div className="flex h-full flex-col">
      <PageHeader
        title="Connection chain"
        description="Send traffic through an extra hop to reach blocked servers, or to hide your exit address."
        actions={
          setups.length > 1 ? (
            <SetupPicker
              setups={setups}
              value={setupId}
              onValueChange={setSetupId}
              fallbackId={defaultSetup?.id}
              className="w-56"
              ariaLabel="Setup"
            />
          ) : undefined
        }
      />

      <PageBody>
        <div className="mx-auto w-full max-w-3xl px-4 py-6 sm:px-6">
          <Card className="gap-0 py-0 shadow-none">
            <CardContent className="flex flex-col p-4 sm:p-5">
              {/* 1. Device */}
              <div className="flex items-center justify-between gap-3 rounded-xl border border-hairline bg-field px-4 py-3">
                <span className="text-[13px] font-medium">This device</span>
                <span className="text-[12px] text-muted-foreground">
                  Local app traffic
                </span>
              </div>

              <Connector />

              {/* 2. Unblocker */}
              <div
                className={`rounded-xl border p-4 transition-colors ${
                  isUnblocker
                    ? "border-warning/40 bg-warning-soft"
                    : "border-hairline bg-card"
                }`}
              >
                <div className="flex items-start justify-between gap-4">
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <span
                        className={`size-1.5 rounded-full ${
                          isUnblocker ? "bg-warning" : "bg-hairline-strong"
                        }`}
                        aria-hidden="true"
                      />
                      <span className="text-sm font-medium">Proxy unblocker</span>
                    </div>
                    <p className="mt-1 text-[13px] leading-relaxed text-muted-foreground">
                      Connects through WARP or another profile first, to reach a
                      main server that is blocked.
                    </p>
                  </div>
                  <Switch
                    checked={isUnblocker}
                    onCheckedChange={(on) =>
                      setChainStatus(on ? "unblocker" : "none")
                    }
                    aria-label="Use the proxy unblocker hop"
                  />
                </div>

                {isUnblocker && chain && (
                  <div className="mt-4 flex flex-col gap-4">
                    {renderModeBar(chain.unblockerMode, (m) =>
                      saveChain({
                        unblockerMode: m,
                        ...(m === "profile" &&
                        (!chain.unblockerProfileId ||
                          !hopOptions.some(
                            (o) => o.value === chain.unblockerProfileId,
                          )) &&
                        hopOptions[0]
                          ? { unblockerProfileId: hopOptions[0].value }
                          : {}),
                      }),
                    )}
                    {chain.unblockerMode === "warp"
                      ? renderWarpControls()
                      : renderProfileSelector(chain.unblockerProfileId, (id) =>
                          saveChain({ unblockerProfileId: id }),
                        )}
                  </div>
                )}
              </div>

              <Connector />

              {/* 3. Main profile */}
              <div className="flex items-center justify-between gap-3 rounded-xl border border-hairline bg-field px-4 py-3">
                <div className="min-w-0">
                  <div className="text-[11px] text-muted-foreground">
                    Main profile
                  </div>
                  <div className="truncate text-[13px] font-medium">
                    {mainProfile?.name ?? "None selected"}
                  </div>
                </div>
                {mainProfile && (
                  <span className="shrink-0 font-mono text-[11px] tabular-nums text-muted-foreground">
                    {mainProfile.nodes.length} servers
                  </span>
                )}
              </div>

              <Connector />

              {/* 4. Extra security */}
              <div
                className={`rounded-xl border p-4 transition-colors ${
                  isExtra
                    ? "border-success/40 bg-success-soft"
                    : "border-hairline bg-card"
                }`}
              >
                <div className="flex items-start justify-between gap-4">
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <span
                        className={`size-1.5 rounded-full ${
                          isExtra ? "bg-success" : "bg-hairline-strong"
                        }`}
                        aria-hidden="true"
                      />
                      <span className="text-sm font-medium">Extra security</span>
                    </div>
                    <p className="mt-1 text-[13px] leading-relaxed text-muted-foreground">
                      Routes the exit traffic through WARP or a second server, so
                      the address the world sees is not yours.
                    </p>
                  </div>
                  <Switch
                    checked={isExtra}
                    onCheckedChange={(on) =>
                      setChainStatus(on ? "extraSecurity" : "none")
                    }
                    aria-label="Use the extra security hop"
                  />
                </div>

                {isExtra && chain && (
                  <div className="mt-4 flex flex-col gap-4">
                    {renderModeBar(chain.extraSecurityMode, (m) =>
                      saveChain({
                        extraSecurityMode: m,
                        ...(m === "profile" &&
                        (!chain.extraSecurityProfileId ||
                          !hopOptions.some(
                            (o) => o.value === chain.extraSecurityProfileId,
                          )) &&
                        hopOptions[0]
                          ? { extraSecurityProfileId: hopOptions[0].value }
                          : {}),
                      }),
                    )}
                    {chain.extraSecurityMode === "warp"
                      ? renderWarpControls()
                      : renderProfileSelector(chain.extraSecurityProfileId, (id) =>
                          saveChain({ extraSecurityProfileId: id }),
                        )}
                  </div>
                )}
              </div>

              <Connector />

              {/* 5. Internet */}
              <div className="flex items-center justify-between gap-3 rounded-xl border border-hairline bg-field px-4 py-3">
                <span className="text-[13px] font-medium">Internet</span>
                <span className="text-[12px] text-muted-foreground">
                  Destination
                </span>
              </div>
            </CardContent>
          </Card>

          <div className="mt-4 flex items-start gap-2 rounded-xl border border-hairline bg-field px-4 py-3 text-[12px] leading-relaxed text-muted-foreground">
            <ChevronDown
              className="mt-0.5 size-3.5 shrink-0 rotate-[-90deg]"
              strokeWidth={1.6}
              aria-hidden="true"
            />
            <p>
              One hop at a time. The unblocker sits in front of the main
              profile, the extra security sits behind it. Turning one on turns
              the other off.
            </p>
          </div>
        </div>
      </PageBody>
    </div>
  );
}
