import React, { useEffect, useState } from "react"
import { ArrowRight, Check, Plus, Route, Trash2 } from "lucide-react"
import { PageBody, PageHeader } from "../components/PageHeader"
import { SetupPicker } from "../components/SetupPicker"
import { Badge } from "../components/ui/badge"
import { Button } from "../components/ui/button"
import { Card, CardContent } from "../components/ui/card"
import { Field, FieldGroup, FieldLabel } from "../components/ui/field"
import { Input } from "../components/ui/input"
import { SelectField } from "@/components/SelectField"
import { Switch } from "@/components/ui/switch"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { api } from "../lib/tauri";
import { loadUiState, saveUiState } from "../lib/uiState";
import { useLumina } from "../store/useLuminaStore";
import type {
  DnsRule,
  RegionPreset,
  RouteRule,
  RouteTestResult,
  RuleAction,
  RuleMatchType,
  RuleSetSubscription,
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
  { value: "processName", label: "App / process name (TUN)" },
  { value: "processPath", label: "Process path (TUN)" },
];

const RULE_SET_PRESETS: {
  name: string;
  tag: string;
  url: string;
  format: "binary" | "source";
  action: RuleAction;
}[] = [
  {
    name: "OISD Ad Block",
    tag: "oisd-big",
    url: "https://raw.githubusercontent.com/SagerNet/sing-geosite/rule-set/geosite-category-ads-all.srs",
    format: "binary",
    action: "block",
  },
  {
    name: "GeoSite Iran",
    tag: "geosite-ir",
    url: "https://raw.githubusercontent.com/SagerNet/sing-geosite/rule-set/geosite-ir.srs",
    format: "binary",
    action: "direct",
  },
  {
    name: "GeoSite China",
    tag: "geosite-cn",
    url: "https://raw.githubusercontent.com/SagerNet/sing-geosite/rule-set/geosite-cn.srs",
    format: "binary",
    action: "direct",
  },
  {
    name: "GeoSite Russia",
    tag: "geosite-ru",
    url: "https://raw.githubusercontent.com/SagerNet/sing-geosite/rule-set/geosite-category-ru.srs",
    format: "binary",
    action: "direct",
  },
];

const ACTIONS: { value: RuleAction; label: string }[] = [
  { value: "direct", label: "Direct" },
  { value: "proxy", label: "Proxy" },
  { value: "block", label: "Block" },
];

export function RoutingPage() {
  const {
    setups,
    defaultSetup,
    saveRouteRules,
    updateSetup,
    settings,
    saveSettings,
    showToast,
  } = useLumina();

  const [setupId, setSetupId] = useState<string | null>(() =>
    loadUiState("routing.setup")
  );
  const [matchType, setMatchType] = useState<RuleMatchType>("domainSuffix");
  const [value, setValue] = useState("");
  const [action, setAction] = useState<RuleAction>("direct");
  const [note, setNote] = useState("");
  const [testQuery, setTestQuery] = useState("");
  const [testPort, setTestPort] = useState("");
  const [testingRoute, setTestingRoute] = useState(false);
  const [testResult, setTestResult] = useState<RouteTestResult | null>(null);
  const [rsName, setRsName] = useState("");
  const [rsUrl, setRsUrl] = useState("");
  const [rsAction, setRsAction] = useState<RuleAction>("block");
  const [rsFormat, setRsFormat] = useState<"binary" | "source">("binary");
  const [dnsDomain, setDnsDomain] = useState("");
  const [dnsServer, setDnsServer] = useState("direct");
  // The rule form builds on the rules of the render it was submitted in, so
  // a second submission while the first is in flight would drop a rule.
  const [savingRule, setSavingRule] = useState(false);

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
    if (savingRule) return;
    if (!setup || !value.trim()) return;
    const nextRule: RouteRule = {
      id: crypto.randomUUID(),
      enabled: true,
      matchType,
      value: value.trim(),
      action,
      note: note.trim() || null,
    };
    setSavingRule(true);
    try {
      await saveRouteRules([...rules, nextRule], setup.id);
      setValue("");
      setNote("");
      showToast("Route rule added", "success");
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setSavingRule(false);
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

  const handleTestRoute = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!setup || !testQuery.trim()) return;
    const parsedPort = testPort.trim() ? Number(testPort.trim()) : undefined;
    if (
      parsedPort !== undefined &&
      (!Number.isInteger(parsedPort) || parsedPort < 1 || parsedPort > 65535)
    ) {
      showToast("Port must be between 1 and 65535", "error");
      return;
    }
    setTestingRoute(true);
    try {
      const res = await api.testRoute(testQuery.trim(), setup.id, parsedPort);
      setTestResult(res);
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "error");
    } finally {
      setTestingRoute(false);
    }
  };

  const ruleSets = settings.ruleSets ?? [];
  const dnsRules = settings.dnsRules ?? [];

  // The callers need to know whether the save worked: a failed save must
  // not clear the fields or claim success.
  const saveRuleSets = async (next: RuleSetSubscription[]): Promise<boolean> => {
    try {
      await saveSettings({ ...settings, ruleSets: next });
      return true;
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "error");
      return false;
    }
  };

  const handleAddRuleSet = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!rsName.trim() || !rsUrl.trim()) return;
    const tag = rsName
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9-]+/g, "-")
      .replace(/^-|-$/g, "") || `rs-${Date.now().toString(36)}`;
    const next: RuleSetSubscription = {
      id: crypto.randomUUID(),
      tag,
      name: rsName.trim(),
      url: rsUrl.trim(),
      format: rsFormat,
      action: rsAction,
      enabled: true,
      updateIntervalHours: 24,
      lastUpdated: null,
    };
    const saved = await saveRuleSets([...ruleSets, next]);
    if (!saved) return;
    setRsName("");
    setRsUrl("");
    showToast("Rule-set subscription added", "success");
  };

  const handleAddPresetRuleSet = async (preset: (typeof RULE_SET_PRESETS)[number]) => {
    if (ruleSets.some((r) => r.tag === preset.tag)) {
      showToast(`${preset.name} is already added`, "info");
      return;
    }
    const next: RuleSetSubscription = {
      id: crypto.randomUUID(),
      tag: preset.tag,
      name: preset.name,
      url: preset.url,
      format: preset.format,
      action: preset.action,
      enabled: true,
      updateIntervalHours: 24,
      lastUpdated: null,
    };
    const saved = await saveRuleSets([...ruleSets, next]);
    if (!saved) return;
    showToast(`Added ${preset.name}`, "success");
  };

  const saveDnsRules = async (next: DnsRule[]): Promise<boolean> => {
    try {
      await saveSettings({ ...settings, dnsRules: next });
      return true;
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "error");
      return false;
    }
  };

  const handleAddDnsRule = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!dnsDomain.trim()) return;
    const next: DnsRule = {
      id: crypto.randomUUID(),
      enabled: true,
      domainSuffix: dnsDomain.trim(),
      server: dnsServer.trim() || "direct",
    };
    const saved = await saveDnsRules([...dnsRules, next]);
    if (!saved) return;
    setDnsDomain("");
    showToast("Split DNS rule added", "success");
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
                    disabled={savingRule}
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

          <section className="flex flex-col gap-3">
            <h2 className="text-[11px] font-medium text-muted-foreground">
              Route tester
            </h2>
            <Card className="gap-0 py-0">
              <CardContent className="flex flex-col gap-4 p-5">
                <form
                  onSubmit={handleTestRoute}
                  className="grid gap-3 md:grid-cols-[minmax(0,1fr)_120px_auto] md:items-end"
                >
                  <Field>
                    <FieldLabel htmlFor="route-test-query">
                      Destination (domain, URL, or IP)
                    </FieldLabel>
                    <Input
                      id="route-test-query"
                      value={testQuery}
                      onChange={(e) => setTestQuery(e.target.value)}
                      placeholder="example.com, 192.168.1.1, or https://site.ir:443"
                    />
                  </Field>
                  <Field>
                    <FieldLabel htmlFor="route-test-port">
                      Port (optional)
                    </FieldLabel>
                    <Input
                      id="route-test-port"
                      value={testPort}
                      onChange={(e) => setTestPort(e.target.value)}
                      placeholder="443"
                      inputMode="numeric"
                    />
                  </Field>
                  <Button
                    type="submit"
                    disabled={!setup || !testQuery.trim() || testingRoute}
                    className="md:w-auto"
                  >
                    <Route className="size-4" aria-hidden="true" />
                    {testingRoute ? "Testing..." : "Test route"}
                  </Button>
                </form>

                {testResult && (
                  <div className="flex flex-col gap-3 rounded-lg border border-hairline bg-panel p-4">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex flex-wrap items-center gap-2">
                        <Badge
                          variant={
                            testResult.action === "block"
                              ? "destructive"
                              : testResult.action === "direct"
                                ? "secondary"
                                : "default"
                          }
                          className="uppercase"
                        >
                          {testResult.action}
                        </Badge>
                        <span className="font-mono text-[13px] font-medium">
                          {testResult.outboundLabel}
                        </span>
                      </div>
                      <span className="text-[12px] text-muted-foreground">
                        {testResult.matchedRule} ({testResult.matchedSource})
                      </span>
                    </div>

                    {testResult.path.length > 0 && (
                      <div className="flex flex-wrap items-center gap-2 pt-1">
                        {testResult.path.map((step, idx) => (
                          <React.Fragment key={`${step.kind}-${idx}`}>
                            {idx > 0 && (
                              <ArrowRight
                                className="size-3.5 shrink-0 text-muted-foreground"
                                aria-hidden="true"
                              />
                            )}
                            <div className="rounded-md border border-hairline bg-card px-2.5 py-1.5">
                              <div className="text-[11px] font-medium">
                                {step.label}
                              </div>
                              <div className="text-[10px] text-muted-foreground">
                                {step.detail}
                              </div>
                            </div>
                          </React.Fragment>
                        ))}
                      </div>
                    )}
                  </div>
                )}
              </CardContent>
            </Card>
          </section>

          <section className="flex flex-col gap-3">
            <h2 className="text-[11px] font-medium text-muted-foreground">
              Rule-set subscriptions (SRS / Geosite)
            </h2>
            <Card className="gap-0 py-0">
              <CardContent className="flex flex-col gap-4 p-5">
                <div className="flex flex-wrap gap-2">
                  {RULE_SET_PRESETS.map((preset) => (
                    <Button
                      key={preset.tag}
                      type="button"
                      variant="outline"
                      size="sm"
                      onClick={() => void handleAddPresetRuleSet(preset)}
                    >
                      <Plus className="size-3.5" aria-hidden="true" />
                      {preset.name}
                    </Button>
                  ))}
                </div>

                <form
                  onSubmit={handleAddRuleSet}
                  className="grid gap-3 md:grid-cols-[160px_minmax(0,1fr)_120px_120px_auto] md:items-end"
                >
                  <Field>
                    <FieldLabel htmlFor="rs-name">Name</FieldLabel>
                    <Input
                      id="rs-name"
                      value={rsName}
                      onChange={(e) => setRsName(e.target.value)}
                      placeholder="Custom blocklist"
                    />
                  </Field>
                  <Field>
                    <FieldLabel htmlFor="rs-url">Remote .srs / .json URL</FieldLabel>
                    <Input
                      id="rs-url"
                      value={rsUrl}
                      onChange={(e) => setRsUrl(e.target.value)}
                      placeholder="https://example.com/list.srs"
                    />
                  </Field>
                  <Field>
                    <FieldLabel>Format</FieldLabel>
                    <SelectField
                      value={rsFormat}
                      onValueChange={(v) => setRsFormat(v as "binary" | "source")}
                      options={[
                        { value: "binary", label: "Binary (.srs)" },
                        { value: "source", label: "Source (.json)" },
                      ]}
                    />
                  </Field>
                  <Field>
                    <FieldLabel>Action</FieldLabel>
                    <SelectField
                      value={rsAction}
                      onValueChange={(v) => setRsAction(v as RuleAction)}
                      options={ACTIONS}
                    />
                  </Field>
                  <Button type="submit" disabled={!rsName.trim() || !rsUrl.trim()}>
                    <Plus className="size-4" aria-hidden="true" />
                    Add
                  </Button>
                </form>

                {ruleSets.length > 0 && (
                  <div className="divide-y divide-hairline overflow-hidden rounded-lg border border-hairline">
                    {ruleSets.map((rs) => (
                      <div
                        key={rs.id}
                        className="flex flex-wrap items-center justify-between gap-3 px-4 py-3"
                      >
                        <div className="flex min-w-0 flex-1 items-center gap-3">
                          <Switch
                            checked={rs.enabled}
                            onCheckedChange={(checked) =>
                              void saveRuleSets(
                                ruleSets.map((item) =>
                                  item.id === rs.id
                                    ? { ...item, enabled: checked }
                                    : item
                                )
                              )
                            }
                            aria-label={`Enable rule-set ${rs.name}`}
                          />
                          <div className="min-w-0">
                            <div className="truncate text-[13px] font-medium">
                              {rs.name}
                            </div>
                            <div className="truncate font-mono text-[11px] text-muted-foreground">
                              {rs.url}
                            </div>
                          </div>
                        </div>
                        <div className="flex items-center gap-2">
                          <Badge variant="outline">{rs.action}</Badge>
                          <Button
                            type="button"
                            variant="ghost"
                            size="icon-sm"
                            aria-label={`Delete rule-set ${rs.name}`}
                            onClick={() =>
                              void saveRuleSets(
                                ruleSets.filter((item) => item.id !== rs.id)
                              )
                            }
                            className="text-muted-foreground hover:text-danger"
                          >
                            <Trash2 aria-hidden="true" />
                          </Button>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </CardContent>
            </Card>
          </section>

          <section className="flex flex-col gap-3">
            <h2 className="text-[11px] font-medium text-muted-foreground">
              Split DNS rules
            </h2>
            <Card className="gap-0 py-0">
              <CardContent className="flex flex-col gap-4 p-5">
                <form
                  onSubmit={handleAddDnsRule}
                  className="grid gap-3 md:grid-cols-[minmax(0,1fr)_220px_auto] md:items-end"
                >
                  <Field>
                    <FieldLabel htmlFor="dns-domain">Domain suffix</FieldLabel>
                    <Input
                      id="dns-domain"
                      value={dnsDomain}
                      onChange={(e) => setDnsDomain(e.target.value)}
                      placeholder="corp.internal or ir"
                    />
                  </Field>
                  <Field>
                    <FieldLabel htmlFor="dns-server">Resolver (direct / remote / DoH URL)</FieldLabel>
                    <Input
                      id="dns-server"
                      value={dnsServer}
                      onChange={(e) => setDnsServer(e.target.value)}
                      placeholder="direct"
                    />
                  </Field>
                  <Button type="submit" disabled={!dnsDomain.trim()}>
                    <Plus className="size-4" aria-hidden="true" />
                    Add DNS rule
                  </Button>
                </form>

                {dnsRules.length > 0 && (
                  <div className="divide-y divide-hairline overflow-hidden rounded-lg border border-hairline">
                    {dnsRules.map((dr) => (
                      <div
                        key={dr.id}
                        className="flex items-center justify-between gap-3 px-4 py-3"
                      >
                        <div className="flex min-w-0 flex-1 items-center gap-3">
                          <Switch
                            checked={dr.enabled}
                            onCheckedChange={(checked) =>
                              void saveDnsRules(
                                dnsRules.map((item) =>
                                  item.id === dr.id
                                    ? { ...item, enabled: checked }
                                    : item
                                )
                              )
                            }
                            aria-label={`Enable DNS rule for ${dr.domainSuffix}`}
                          />
                          <span className="truncate font-mono text-[13px]">
                            {dr.domainSuffix}
                          </span>
                        </div>
                        <div className="flex items-center gap-2">
                          <Badge variant="secondary" className="font-mono text-[11px]">
                            {dr.server}
                          </Badge>
                          <Button
                            type="button"
                            variant="ghost"
                            size="icon-sm"
                            aria-label={`Delete DNS rule for ${dr.domainSuffix}`}
                            onClick={() =>
                              void saveDnsRules(
                                dnsRules.filter((item) => item.id !== dr.id)
                              )
                            }
                            className="text-muted-foreground hover:text-danger"
                          >
                            <Trash2 aria-hidden="true" />
                          </Button>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </CardContent>
            </Card>
          </section>
        </div>
      </PageBody>
    </div>
  );
}
