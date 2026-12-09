import React, { useEffect, useState } from "react"
import { Check, Plus, Trash2 } from "lucide-react"
import { PageBody, PageHeader } from "../components/PageHeader"
import { SetupPicker } from "../components/SetupPicker"
import { Button } from "../components/ui/button"
import { Card, CardContent } from "../components/ui/card"
import { Field, FieldGroup, FieldLabel } from "../components/ui/field"
import { Input } from "../components/ui/input"
import { SelectField } from "@/components/SelectField"
import { Switch } from "@/components/ui/switch"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { loadUiState, saveUiState } from "../lib/uiState";
import { useLumina } from "../store/useLuminaStore";
import type {
  RegionPreset,
  RouteRule,
  RuleAction,
  RuleMatchType,
} from "../types/lumina";

const REGION_PRESETS: { id: RegionPreset; label: string; desc: string }[] = [
  { id: "bypassLan", label: "Bypass LAN", desc: "Private addresses go direct" },
  { id: "iran", label: "Iran", desc: "Direct .ir and private addresses" },
  { id: "china", label: "China", desc: "Direct .cn and private addresses" },
  { id: "russia", label: "Russia", desc: "Direct .ru, .su and private addresses" },
  { id: "global", label: "Global", desc: "Send everything through the proxy" },
];

const MATCH_TYPES: { value: RuleMatchType; label: string }[] = [
  { value: "domainSuffix", label: "Domain suffix" },
  { value: "domain", label: "Exact domain" },
  { value: "domainKeyword", label: "Domain keyword" },
  { value: "ipCidr", label: "IP CIDR" },
  { value: "port", label: "Port" },
];

const ACTIONS: { value: RuleAction; label: string }[] = [
  { value: "direct", label: "Direct" },
  { value: "proxy", label: "Proxy" },
  { value: "block", label: "Block" },
];

export function RoutingPage() {
  const { setups, defaultSetup, saveRouteRules, updateSetup, showToast } =
    useLumina();

  const [setupId, setSetupId] = useState<string | null>(() =>
    loadUiState("routing.setup")
  );
  const [matchType, setMatchType] = useState<RuleMatchType>("domainSuffix");
  const [value, setValue] = useState("");
  const [action, setAction] = useState<RuleAction>("direct");
  const [note, setNote] = useState("");

  // The rules belong to a setup. The default one is the one shown first.
  useEffect(() => {
    if (setupId && setups.some((s) => s.id === setupId)) return;
    setSetupId(defaultSetup?.id ?? setups[0]?.id ?? null);
  }, [setups, defaultSetup, setupId]);

  // The setup this page is about is remembered.
  useEffect(() => {
    saveUiState("routing.setup", setupId);
  }, [setupId]);

  const setup = setups.find((s) => s.id === setupId) ?? null;
  const rules = setup?.rules ?? [];

  const handleRegionChange = async (preset: string) => {
    if (!setup || !preset || preset === setup.regionPreset) return;
    try {
      await updateSetup({ ...setup, regionPreset: preset as RegionPreset });
      showToast(`Region preset set to ${preset}`, "success");
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const handleAddRule = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!setup || !value.trim()) return;
    const nextRule: RouteRule = {
      id: crypto.randomUUID(),
      enabled: true,
      matchType,
      value: value.trim(),
      action,
      note: note.trim() || null,
    };
    try {
      await saveRouteRules([...rules, nextRule], setup.id);
      setValue("");
      setNote("");
      showToast("Route rule added", "success");
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const toggleRule = async (id: string) => {
    if (!setup) return;
    try {
      await saveRouteRules(
        rules.map((r) => (r.id === id ? { ...r, enabled: !r.enabled } : r)),
        setup.id,
      );
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  const deleteRule = async (id: string) => {
    if (!setup) return;
    try {
      await saveRouteRules(rules.filter((r) => r.id !== id), setup.id);
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  return (
    <div className="flex h-full flex-col">
      <PageHeader
        title="Routing"
        description="Decide which traffic travels through the proxy and which goes out directly."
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
        <div className="mx-auto flex w-full max-w-5xl flex-col gap-8 px-4 py-6 sm:px-6">
          {/* ------------------------------------------------- presets */}
          <section className="flex flex-col gap-3">
            <div className="flex flex-col gap-1">
              <h2 className="font-heading text-sm font-semibold">Region preset</h2>
              <p className="text-[13px] text-muted-foreground">
                A starting point for the built-in rules. Custom rules below are
                always applied on top.
              </p>
            </div>

            <ToggleGroup
              type="single"
              variant="outline"
              value={setup?.regionPreset ?? "bypassLan"}
              onValueChange={handleRegionChange}
              className="grid h-auto w-full grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-5"
            >
              {REGION_PRESETS.map((preset) => {
                const active = setup?.regionPreset === preset.id;
                return (
                  <ToggleGroupItem
                    key={preset.id}
                    value={preset.id}
                    className="h-auto w-full flex-col items-start gap-1 whitespace-normal border-hairline px-3.5 py-3 text-left data-[state=on]:border-primary data-[state=on]:bg-primary/10"
                  >
                    <span className="flex w-full items-center justify-between gap-2">
                      <span className="text-[13px] font-medium">
                        {preset.label}
                      </span>
                      {active && (
                        <Check
                          className="size-3.5 shrink-0 text-primary-strong"
                          strokeWidth={2.25}
                          aria-hidden="true"
                        />
                      )}
                    </span>
                    <span className="w-full text-[11px] font-normal leading-snug text-muted-foreground">
                      {preset.desc}
                    </span>
                  </ToggleGroupItem>
                );
              })}
            </ToggleGroup>
          </section>

          {/* --------------------------------------------------- rules */}
          <section className="flex flex-col gap-3">
            <div className="flex flex-col gap-1">
              <h2 className="font-heading text-sm font-semibold">Custom rules</h2>
              <p className="text-[13px] text-muted-foreground">
                Rules are matched in the order they appear here.
              </p>
            </div>

            <Card className="gap-0 py-0 shadow-none">
              <CardContent className="flex flex-col gap-4 p-4">
                <form
                  onSubmit={handleAddRule}
                  className="flex flex-wrap items-end gap-3"
                >
                  <Field className="w-full sm:w-[170px] sm:shrink-0">
                    <FieldLabel htmlFor="rule-match-type">Match</FieldLabel>
                    <SelectField
                      value={matchType}
                      onValueChange={setMatchType}
                      options={MATCH_TYPES}
                      id="rule-match-type"
                      className="w-full"
                    />
                  </Field>

                  <Field className="w-full sm:min-w-[190px] sm:flex-1">
                    <FieldLabel htmlFor="rule-value">Value</FieldLabel>
                    <Input
                      id="rule-value"
                      type="text"
                      required
                      value={value}
                      onChange={(e) => setValue(e.target.value)}
                      placeholder=".example.com or 10.0.0.0/8"
                    />
                  </Field>

                  <Field className="w-full sm:w-[140px] sm:shrink-0">
                    <FieldLabel htmlFor="rule-action">Action</FieldLabel>
                    <SelectField
                      value={action}
                      onValueChange={setAction}
                      options={ACTIONS}
                      id="rule-action"
                      className="w-full"
                    />
                  </Field>

                  <Field className="w-full sm:w-[150px] sm:flex-1">
                    <FieldLabel htmlFor="rule-note">Note</FieldLabel>
                    <Input
                      id="rule-note"
                      type="text"
                      value={note}
                      onChange={(e) => setNote(e.target.value)}
                      placeholder="Optional"
                    />
                  </Field>

                  <Button
                    type="submit"
                    className="w-full sm:w-auto sm:shrink-0"
                  >
                    <Plus data-icon="inline-start" />
                    Add rule
                  </Button>
                </form>

                <FieldGroup className="gap-0">
                  {rules.length === 0 ? (
                    <p className="rounded-lg border border-dashed border-hairline px-4 py-8 text-center text-[13px] text-muted-foreground">
                      No custom route rules yet. Add one above to send a
                      domain, address or port somewhere specific.
                    </p>
                  ) : (
                    <div className="divide-y divide-hairline overflow-hidden rounded-lg border border-hairline">
                      {rules.map((rule) => (
                        <div
                          key={rule.id}
                          className="flex flex-wrap items-center justify-between gap-x-3 gap-y-2 px-4 py-3"
                        >
                          <div className="flex min-w-0 flex-1 items-center gap-3">
                            <Switch
                              checked={rule.enabled}
                              onCheckedChange={() => toggleRule(rule.id)}
                              aria-label={`Enable the rule for ${rule.value}`}
                              className="shrink-0"
                            />
                            <span className="shrink-0 rounded-[5px] bg-muted px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground">
                              {rule.matchType}
                            </span>
                            <span className="truncate font-mono text-[13px]">
                              {rule.value}
                            </span>
                            {rule.note && (
                              <span className="truncate text-[12px] text-muted-foreground">
                                {rule.note}
                              </span>
                            )}
                          </div>

                          <div className="flex shrink-0 items-center gap-3">
                            <span
                              className={`text-[12px] font-medium ${
                                rule.action === "direct"
                                  ? "text-success"
                                  : rule.action === "block"
                                    ? "text-danger"
                                    : "text-primary-strong"
                              }`}
                            >
                              {rule.action}
                            </span>
                            <Button
                              type="button"
                              variant="ghost"
                              size="icon-sm"
                              aria-label={`Delete the rule for ${rule.value}`}
                              onClick={() => deleteRule(rule.id)}
                              className="text-muted-foreground hover:text-danger"
                            >
                              <Trash2 aria-hidden="true" />
                            </Button>
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </FieldGroup>
              </CardContent>
            </Card>
          </section>
        </div>
      </PageBody>
    </div>
  );
}
