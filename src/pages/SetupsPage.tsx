import { useEffect, useMemo, useState } from "react"
import {
  Check,
  Copy,
  Loader2,
  Pencil,
  Play,
  Plus,
  Power,
  Star,
  Trash2,
} from "lucide-react"
import { PageBody, PageHeader } from "../components/PageHeader"
import { SelectField } from "../components/SelectField"
import { StatusChip } from "../components/Status"
import { loadUiState, saveUiState } from "../lib/uiState"
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog"
import { Button } from "@/components/ui/button"
import { Card, CardContent } from "@/components/ui/card"
import { Field, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { useLumina } from "../store/useLuminaStore"
import type { Setup, SetupView } from "../types/lumina"

const NO_GROUP = "__no_group__";
const NO_PROFILE = "__no_profile__";

/** The chain of a setup, in the words of the setup list. */
function chainLabel(setup: Setup): string {
  if (setup.chain.status === "extraSecurity") return "Extra security";
  if (setup.chain.status === "unblocker") return "Unblocker";
  return "No chain";
}

export function SetupsPage() {
  const {
    setups,
    defaultSetup,
    profiles,
    groups,
    createSetup,
    deleteSetup,
    setDefaultSetup,
    connectSetup,
    disconnectSetup,
    showToast,
  } = useLumina();

  const [creating, setCreating] = useState(false);
  const [newName, setNewName] = useState("");
  const [newMixedPort, setNewMixedPort] = useState("");
  const [newHttpPort, setNewHttpPort] = useState("");
  const [busy, setBusy] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(() =>
    loadUiState("setups.editing")
  );
  const [pendingDelete, setPendingDelete] = useState<SetupView | null>(null);
  const [copied, setCopied] = useState<string | null>(null);

  const others = useMemo(
    () => setups.filter((s) => s.id !== defaultSetup?.id),
    [setups, defaultSetup],
  );

  // The setup that is open is remembered: the app comes back to it.
  useEffect(() => {
    saveUiState("setups.editing", editingId);
  }, [editingId]);

  useEffect(() => {
    if (editingId && !setups.some((s) => s.id === editingId)) {
      setEditingId(null);
    }
  }, [setups, editingId]);

  const handleCreate = async () => {
    const name = newName.trim();
    if (!name) return;
    setBusy(true);
    try {
      const mixed = Number(newMixedPort);
      const http = Number(newHttpPort);
      await createSetup(
        name,
        Number.isFinite(mixed) && mixed > 0 ? mixed : undefined,
        Number.isFinite(http) && http > 0 ? http : undefined,
      );
      setNewName("");
      setNewMixedPort("");
      setNewHttpPort("");
      setCreating(false);
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "error");
    } finally {
      setBusy(false);
    }
  };

  const handleToggle = async (setup: SetupView) => {
    const running =
      setup.status === "connected" || setup.status === "connecting";
    try {
      if (running) {
        await disconnectSetup(setup.id);
      } else {
        await connectSetup(setup.id);
      }
    } catch {
      // the store already told the user
    }
  };

  const handleConfirmDelete = async () => {
    if (!pendingDelete) return;
    const target = pendingDelete;
    setPendingDelete(null);
    try {
      await deleteSetup(target.id);
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "error");
    }
  };

  const copyEndpoint = (label: string, port: number) => {
    navigator.clipboard.writeText(`127.0.0.1:${port}`);
    setCopied(label);
    setTimeout(() => setCopied(null), 1500);
  };

  return (
    <div className="flex h-full flex-col">
      <PageHeader
        title="Setups"
        description="Every setup is an independent proxy endpoint with its own ports, subscription, routing rules and chain. Run as many as you need."
        actions={
          <Button
            type="button"
            onClick={() => setCreating((prev) => !prev)}
            aria-expanded={creating}
          >
            <Plus data-icon="inline-start" />
            New setup
          </Button>
        }
      />

      <PageBody>
        <div className="mx-auto flex w-full max-w-5xl flex-col gap-4 px-4 py-5 sm:px-6">
          {creating && (
            <Card className="gap-0 py-0 shadow-none">
              <CardContent className="flex flex-col gap-4 p-5">
                <div>
                  <h2 className="font-heading text-sm font-semibold">
                    New setup
                  </h2>
                  <p className="mt-0.5 text-[13px] text-muted-foreground">
                    Give it a name and, if you like, the ports it should listen
                    on. Leave the ports empty and Lumina picks free ones.
                  </p>
                </div>

                <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
                  <Field className="sm:col-span-3">
                    <FieldLabel htmlFor="new-setup-name">Name</FieldLabel>
                    <Input
                      id="new-setup-name"
                      type="text"
                      value={newName}
                      autoFocus
                      maxLength={80}
                      onChange={(e) => setNewName(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") void handleCreate();
                      }}
                      placeholder="Games"
                    />
                  </Field>
                  <Field>
                    <FieldLabel htmlFor="new-setup-mixed">Mixed port</FieldLabel>
                    <Input
                      id="new-setup-mixed"
                      type="number"
                      value={newMixedPort}
                      onChange={(e) => setNewMixedPort(e.target.value)}
                      placeholder="Automatic"
                      className="tabular-nums"
                    />
                  </Field>
                  <Field>
                    <FieldLabel htmlFor="new-setup-http">HTTP port</FieldLabel>
                    <Input
                      id="new-setup-http"
                      type="number"
                      value={newHttpPort}
                      onChange={(e) => setNewHttpPort(e.target.value)}
                      placeholder="Automatic"
                      className="tabular-nums"
                    />
                  </Field>
                </div>

                <div className="flex items-center gap-2">
                  <Button
                    type="button"
                    onClick={handleCreate}
                    disabled={busy || !newName.trim()}
                  >
                    {busy && (
                      <Loader2
                        className="animate-spin"
                        data-icon="inline-start"
                      />
                    )}
                    Create setup
                  </Button>
                  <Button
                    type="button"
                    variant="outline"
                    onClick={() => setCreating(false)}
                  >
                    Cancel
                  </Button>
                </div>
              </CardContent>
            </Card>
          )}

          {defaultSetup && (
            <SetupCard
              setup={defaultSetup}
              profiles={profiles}
              groups={groups}
              editing={editingId === defaultSetup.id}
              copied={copied}
              onCopy={copyEndpoint}
              onEdit={() =>
                setEditingId((prev) =>
                  prev === defaultSetup.id ? null : defaultSetup.id,
                )
              }
              onToggle={() => void handleToggle(defaultSetup)}
              onMakeDefault={() => void setDefaultSetup(defaultSetup.id)}
              onDelete={() => setPendingDelete(defaultSetup)}
            />
          )}

          {others.map((setup) => (
            <SetupCard
              key={setup.id}
              setup={setup}
              profiles={profiles}
              groups={groups}
              editing={editingId === setup.id}
              copied={copied}
              onCopy={copyEndpoint}
              onEdit={() =>
                setEditingId((prev) => (prev === setup.id ? null : setup.id))
              }
              onToggle={() => void handleToggle(setup)}
              onMakeDefault={() => void setDefaultSetup(setup.id)}
              onDelete={() => setPendingDelete(setup)}
            />
          ))}

          {setups.length === 0 && !creating && (
            <Card className="gap-0 py-0 shadow-none">
              <CardContent className="px-5 py-10 text-center">
                <p className="text-[13px] text-muted-foreground">
                  No setup yet. Create one to give your applications their own
                  proxy endpoint.
                </p>
              </CardContent>
            </Card>
          )}
        </div>
      </PageBody>

      <AlertDialog
        open={pendingDelete !== null}
        onOpenChange={(open) => !open && setPendingDelete(null)}
      >
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Delete this setup?</AlertDialogTitle>
            <AlertDialogDescription>
              {pendingDelete
                ? `“${pendingDelete.name}” will be removed. Its ports are freed and its rules are lost.`
                : ""}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction
              onClick={(e) => {
                e.preventDefault();
                void handleConfirmDelete();
              }}
              className="bg-destructive text-destructive-foreground hover:bg-destructive/90"
            >
              Delete setup
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}

interface SetupCardProps {
  setup: SetupView;
  profiles: { id: string; name: string }[];
  groups: { group: { id: string; name: string } }[];
  editing: boolean;
  copied: string | null;
  onCopy: (label: string, port: number) => void;
  onEdit: () => void;
  onToggle: () => void;
  onMakeDefault: () => void;
  onDelete: () => void;
}

function SetupCard({
  setup,
  profiles,
  groups,
  editing,
  copied,
  onCopy,
  onEdit,
  onToggle,
  onMakeDefault,
  onDelete,
}: SetupCardProps) {
  const { updateSetup, showToast } = useLumina();
  const [name, setName] = useState(setup.name);
  const [mixedPort, setMixedPort] = useState(String(setup.mixedPort));
  const [httpPort, setHttpPort] = useState(String(setup.httpPort));
  const [groupId, setGroupId] = useState(setup.groupId ?? NO_GROUP);
  const [profileId, setProfileId] = useState(setup.profileId ?? NO_PROFILE);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    setName(setup.name);
    setMixedPort(String(setup.mixedPort));
    setHttpPort(String(setup.httpPort));
    setGroupId(setup.groupId ?? NO_GROUP);
    setProfileId(setup.profileId ?? NO_PROFILE);
  }, [setup]);

  const running =
    setup.status === "connected" || setup.status === "connecting";

  const save = async () => {
    setBusy(true);
    try {
      const next: Setup = {
        ...setup,
        name: name.trim() || setup.name,
        mixedPort: Number(mixedPort) || setup.mixedPort,
        httpPort: Number(httpPort) || setup.httpPort,
        groupId: groupId === NO_GROUP ? null : groupId,
        profileId: profileId === NO_PROFILE ? null : profileId,
      };
      await updateSetup(next);
      showToast("Setup saved", "success");
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "error");
    } finally {
      setBusy(false);
    }
  };

  const boundGroup = groups.find((g) => g.group.id === setup.groupId);
  const boundProfile = profiles.find((p) => p.id === setup.profileId);

  return (
    <Card className="gap-0 py-0 shadow-none">
      <CardContent className="flex flex-col gap-4 p-4 sm:p-5">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-2">
              <span className="truncate text-[15px] font-medium">
                {setup.name}
              </span>
              {setup.default && (
                <span className="rounded-[5px] bg-primary-soft px-1.5 py-0.5 text-[10px] font-medium text-primary-soft-foreground">
                  default
                </span>
              )}
              <StatusChip status={setup.status} />
            </div>
            <div className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-1 text-[12px] text-muted-foreground">
              <span className="truncate">
                {boundGroup
                  ? `Group · ${boundGroup.group.name}`
                  : boundProfile
                    ? `Subscription · ${boundProfile.name}`
                    : "No subscription bound yet"}
              </span>
              <span aria-hidden="true">·</span>
              <span>{chainLabel(setup)}</span>
              {setup.activeNodeName && (
                <>
                  <span aria-hidden="true">·</span>
                  <span className="truncate">{setup.activeNodeName}</span>
                </>
              )}
            </div>
          </div>

          <div className="flex shrink-0 flex-wrap items-center gap-2">
            <Button
              type="button"
              size="sm"
              variant={running ? "outline" : "default"}
              onClick={onToggle}
            >
              {running ? (
                <Power data-icon="inline-start" />
              ) : (
                <Play data-icon="inline-start" />
              )}
              {running ? "Stop" : "Start"}
            </Button>
            <Button
              type="button"
              size="icon-sm"
              variant="ghost"
              aria-label={`Edit the setup ${setup.name}`}
              title="Edit"
              onClick={onEdit}
              className="text-muted-foreground hover:text-foreground"
            >
              <Pencil aria-hidden="true" />
            </Button>
            {!setup.default && (
              <Button
                type="button"
                size="icon-sm"
                variant="ghost"
                aria-label={`Make ${setup.name} the default setup`}
                title="Make default"
                onClick={onMakeDefault}
                className="text-muted-foreground hover:text-foreground"
              >
                <Star aria-hidden="true" />
              </Button>
            )}
            <Button
              type="button"
              size="icon-sm"
              variant="ghost"
              aria-label={`Delete the setup ${setup.name}`}
              title="Delete"
              onClick={onDelete}
              className="text-muted-foreground hover:text-danger"
            >
              <Trash2 aria-hidden="true" />
            </Button>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {(
            [
              { id: "socks", label: "SOCKS", port: setup.mixedPort },
              { id: "http", label: "HTTP", port: setup.httpPort },
            ] as const
          ).map((endpoint) => (
            <button
              key={endpoint.id}
              type="button"
              onClick={() => onCopy(endpoint.id, endpoint.port)}
              className="flex items-center gap-2 rounded-lg border border-hairline bg-field px-3 py-1.5 font-mono text-xs tabular-nums transition-colors hover:border-hairline-strong"
            >
              <span className="text-muted-foreground">{endpoint.label}</span>
              <span>:{endpoint.port}</span>
              {copied === endpoint.id ? (
                <Check
                  className="size-3.5 text-success"
                  strokeWidth={2}
                  aria-hidden="true"
                />
              ) : (
                <Copy
                  className="size-3.5 text-muted-foreground"
                  strokeWidth={1.6}
                  aria-hidden="true"
                />
              )}
            </button>
          ))}
        </div>

        {editing && (
          <div className="flex flex-col gap-4 border-t border-hairline pt-4">
            <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
              <Field className="sm:col-span-3">
                <FieldLabel htmlFor={`setup-name-${setup.id}`}>Name</FieldLabel>
                <Input
                  id={`setup-name-${setup.id}`}
                  type="text"
                  value={name}
                  maxLength={80}
                  onChange={(e) => setName(e.target.value)}
                />
              </Field>
              <Field>
                <FieldLabel htmlFor={`setup-mixed-${setup.id}`}>
                  Mixed port
                </FieldLabel>
                <Input
                  id={`setup-mixed-${setup.id}`}
                  type="number"
                  value={mixedPort}
                  onChange={(e) => setMixedPort(e.target.value)}
                  className="tabular-nums"
                />
              </Field>
              <Field>
                <FieldLabel htmlFor={`setup-http-${setup.id}`}>HTTP port</FieldLabel>
                <Input
                  id={`setup-http-${setup.id}`}
                  type="number"
                  value={httpPort}
                  onChange={(e) => setHttpPort(e.target.value)}
                  className="tabular-nums"
                />
              </Field>
            </div>

            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
              <Field>
                <FieldLabel htmlFor={`setup-group-${setup.id}`}>
                  Group
                </FieldLabel>
                <SelectField
                  value={groupId}
                  onValueChange={setGroupId}
                  options={[
                    { value: NO_GROUP, label: "No group" },
                    ...groups.map((view) => ({
                      value: view.group.id,
                      label: view.group.name,
                    })),
                  ]}
                  id={`setup-group-${setup.id}`}
                  className="w-full"
                />
                <p className="text-[11px] leading-snug text-muted-foreground">
                  A group wins over a subscription. Two setups on the same
                  group share the server it points at.
                </p>
              </Field>
              <Field>
                <FieldLabel htmlFor={`setup-profile-${setup.id}`}>
                  Subscription
                </FieldLabel>
                <SelectField
                  value={profileId}
                  onValueChange={setProfileId}
                  options={[
                    { value: NO_PROFILE, label: "First subscription" },
                    ...profiles.map((profile) => ({
                      value: profile.id,
                      label: profile.name,
                    })),
                  ]}
                  id={`setup-profile-${setup.id}`}
                  className="w-full"
                />
                <p className="text-[11px] leading-snug text-muted-foreground">
                  Used when the setup does not run through a group.
                </p>
              </Field>
            </div>

            <div className="flex items-center gap-2">
              <Button type="button" onClick={save} disabled={busy}>
                {busy && (
                  <Loader2 className="animate-spin" data-icon="inline-start" />
                )}
                Save setup
              </Button>
              <Button type="button" variant="outline" onClick={onEdit}>
                Cancel
              </Button>
            </div>
          </div>
        )}
      </CardContent>
    </Card>
  );
}
