import { useAutosave } from "@/hooks/useAutosave";
import { useState } from "react"
import {
  Check,
  Copy,
  FolderSync,
  Link2,
  Pencil,
  Plus,
  QrCode,
  RefreshCw,
  Trash2,
} from "lucide-react"
import { PageBody, PageHeader } from "../components/PageHeader"
import { UsageMeter } from "../components/UsageMeter"
import { Button } from "../components/ui/button"
import { Card, CardContent } from "../components/ui/card"
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "../components/ui/alert-dialog"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "../components/ui/dialog"
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "../components/ui/empty"
import { Field, FieldGroup, FieldLabel } from "../components/ui/field"
import { Input } from "../components/ui/input"
import { displayName, formatBytes, formatRemainingDays } from "../lib/format";
import { useLumina } from "../store/useLuminaStore";
import type { Profile } from "../types/lumina";

function formatUpdatedDate(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "Unknown";
  return date.toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function ProfilesPage() {
  const {
    profiles,
    activeProfileId,
    activeGroup,
    setActiveProfile,
    updateProfileSubscription,
    updateProfileMeta,
    deleteProfile,
    setAddModalOpen,
    showToast,
  } = useLumina();

  const [updatingId, setUpdatingId] = useState<string | null>(null);
  const [editing, setEditing] = useState<Profile | null>(null);
  const [editName, setEditName] = useState("");
  const [editUrl, setEditUrl] = useState("");
  const profileSave = useAutosave(
    ({ id, name, url }: { id: string; name: string; url: string | null }) => updateProfileMeta(id, name, url),
    (error) => showToast(String(error), "error"),
  );
  const [pendingDelete, setPendingDelete] = useState<Profile | null>(null);
  const [qrModal, setQrModal] = useState<{
    name: string;
    payload: string;
    svg: string;
  } | null>(null);

  const openQrShare = async (profile: Profile) => {
    const payload =
      profile.url ||
      profile.nodes.find((n) => n.rawUri)?.rawUri ||
      "";
    if (!payload) {
      showToast("This profile has no URL or shareable node URI", "error");
      return;
    }
    try {
      // The library is only needed when the code is drawn, so it is not
      // part of the bundle that every start of the app loads.
      const { default: QRCode } = await import("qrcode");
      const svg = await QRCode.toString(payload, {
        type: "svg",
        margin: 1,
        width: 200,
      });
      setQrModal({ name: profile.name, payload, svg });
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "error");
    }
  };

  const handleUpdate = async (id: string) => {
    setUpdatingId(id);
    try {
      await updateProfileSubscription(id);
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      setUpdatingId(null);
    }
  };

  const openEdit = (profile: Profile) => {
    setEditing(profile);
    setEditName(profile.name);
    setEditUrl(profile.url ?? "");
  };

  const validUrl = (value: string) => {
    if (!value.trim()) return true;
    try {
      const url = new URL(value.trim());
      return url.protocol === "https:" || url.protocol === "http:";
    } catch {
      return false;
    }
  };

  const updateEdit = (name: string, url: string) => {
    setEditName(name);
    setEditUrl(url);
    if (!editing || !name.trim() || !validUrl(url)) {
      profileSave.cancelPending();
      return;
    }
    profileSave.schedule({ id: editing.id, name: name.trim(), url: url.trim() || null });
  };

  const closeEdit = () => {
    void profileSave.flush();
    setEditing(null);
  };

  const handleConfirmDelete = async () => {
    if (!pendingDelete) return;
    const target = pendingDelete;
    setPendingDelete(null);
    try {
      await deleteProfile(target.id);
    } catch (err) {
      showToast(String(err), "error");
    }
  };

  return (
    <div className="flex h-full flex-col">
      <PageHeader
        title="Profiles"
        description="Select a profile to use its servers for the default tunnel."
        actions={
          <Button type="button" onClick={() => setAddModalOpen(true)}>
            <Plus data-icon="inline-start" />
            Add profile
          </Button>
        }
      />

      <PageBody>
        <div className="mx-auto w-full max-w-6xl px-4 py-5 sm:px-6">
          {profiles.length === 0 ? (
            <Empty className="mx-auto max-w-md">
              <EmptyHeader>
                <EmptyMedia variant="icon">
                  <FolderSync aria-hidden="true" />
                </EmptyMedia>
                <EmptyTitle>No profiles yet</EmptyTitle>
                <EmptyDescription>
                  Import a subscription link, or paste VLESS, VMess, Trojan,
                  Shadowsocks, Hysteria2 or TUIC links.
                </EmptyDescription>
              </EmptyHeader>
              <EmptyContent>
                <Button type="button" onClick={() => setAddModalOpen(true)}>
                  <Plus data-icon="inline-start" />
                  Add profile
                </Button>
              </EmptyContent>
            </Empty>
          ) : (
            <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,300px),1fr))] gap-4">
              {profiles.map((profile) => {
                const active = !activeGroup && profile.id === activeProfileId;
                const sub = profile.subscriptionInfo;
                const used = (sub?.upload ?? 0) + (sub?.download ?? 0);
                const total = sub?.total ?? 0;
                const days = formatRemainingDays(sub?.expire);

                return (
                  <Card
                    key={profile.id}
                    className={`relative gap-3 py-3.5 transition-colors hover:border-hairline-strong ${
                      active ? "ring-primary-strong bg-primary-soft" : ""
                    }`}
                  >
                    {/*
                      One button picks the profile. It sits beside the card
                      content instead of wrapping it, so the update, edit and
                      delete actions stay independent controls.
                    */}
                    <button
                      type="button"
                      aria-pressed={active}
                      onClick={() =>
                        void setActiveProfile(profile.id).catch((err) =>
                          showToast(String(err), "error")
                        )
                      }
                      className="focus-ring-inset absolute inset-0 z-0 rounded-[inherit]"
                    >
                      <span className="sr-only">
                        {active
                          ? `Active profile: ${profile.name}`
                          : `Make ${profile.name} the active profile`}
                      </span>
                    </button>

                    <CardContent className="pointer-events-none relative z-10 flex flex-col gap-3 px-4">
                      <div className="flex items-start justify-between gap-3">
                        <div className="flex min-w-0 flex-col gap-1">
                          <div className="flex items-center gap-2">
                            {active && (
                              <Check
                                className="size-3.5 shrink-0 text-primary-strong"
                                strokeWidth={2.25}
                                aria-hidden="true"
                              />
                            )}
                            <span className="truncate text-sm font-medium">
                              {displayName(profile.name)}
                            </span>
                          </div>
                          <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[11px] tabular-nums text-muted-foreground">
                            <span>{profile.nodes.length} servers</span>
                            <span aria-hidden="true">·</span>
                            <span>{formatUpdatedDate(profile.lastUpdated)}</span>
                            {days && (
                              <>
                                <span aria-hidden="true">·</span>
                                <span>{days}</span>
                              </>
                            )}
                          </div>
                          {profile.url && (
                            <div className="flex min-w-0 items-center gap-1.5 text-[11px] text-muted-foreground">
                              <Link2
                                className="size-3 shrink-0"
                                strokeWidth={1.6}
                                aria-hidden="true"
                              />
                              <span className="truncate">{profile.url}</span>
                            </div>
                          )}
                        </div>

                        <div className="flex shrink-0 items-center gap-2">
                          {profile.url && (
                            <Button
                              type="button"
                              variant="ghost"
                              size="icon-sm"
                              aria-label={`Update ${profile.name}`}
                              title="Update subscription"
                              onClick={(e) => {
                                e.stopPropagation();
                                handleUpdate(profile.id);
                              }}
                              disabled={updatingId === profile.id}
                              className="pointer-events-auto text-muted-foreground hover:text-foreground"
                            >
                              <RefreshCw
                                className={
                                  updatingId === profile.id ? "animate-spin" : undefined
                                }
                                aria-hidden="true"
                              />
                            </Button>
                          )}
                          <Button
                            type="button"
                            variant="ghost"
                            size="icon-sm"
                            aria-label={`Share ${profile.name} QR`}
                            title="Share QR code"
                            onClick={(e) => {
                              e.stopPropagation();
                              void openQrShare(profile);
                            }}
                            className="pointer-events-auto text-muted-foreground hover:text-foreground"
                          >
                            <QrCode aria-hidden="true" />
                          </Button>
                          <Button
                            type="button"
                            variant="ghost"
                            size="icon-sm"
                            aria-label={`Edit ${profile.name}`}
                            title="Edit profile"
                            onClick={(e) => {
                              e.stopPropagation();
                              openEdit(profile);
                            }}
                            className="pointer-events-auto text-muted-foreground hover:text-foreground"
                          >
                            <Pencil aria-hidden="true" />
                          </Button>
                          <Button
                            type="button"
                            variant="ghost"
                            size="icon-sm"
                            aria-label={`Delete ${profile.name}`}
                            title="Delete profile"
                            onClick={(e) => {
                              e.stopPropagation();
                              setPendingDelete(profile);
                            }}
                            className="pointer-events-auto text-muted-foreground hover:text-danger"
                          >
                            <Trash2 aria-hidden="true" />
                          </Button>
                        </div>
                      </div>

                      {total > 0 && (
                        <UsageMeter used={used} total={total} formatBytes={formatBytes} />
                      )}
                    </CardContent>
                  </Card>
                );
              })}
            </div>
          )}
        </div>
      </PageBody>

      <Dialog open={editing !== null} onOpenChange={(open) => !open && closeEdit()}>
        <DialogContent className="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>Edit profile</DialogTitle>
            <DialogDescription>
              Rename the profile or point it at a different subscription address.
            </DialogDescription>
          </DialogHeader>

          <div className="flex flex-col gap-5">
            <FieldGroup>
              <Field>
                <FieldLabel htmlFor="edit-profile-name">Profile name</FieldLabel>
                <Input
                  id="edit-profile-name"
                  type="text"
                  required
                  value={editName}
                  onChange={(e) => updateEdit(e.target.value, editUrl)}
                />
              </Field>
              <Field>
                <FieldLabel htmlFor="edit-profile-url">
                  Subscription address (optional)
                </FieldLabel>
                <Input
                  id="edit-profile-url"
                  type="url"
                  value={editUrl}
                  onChange={(e) => updateEdit(editName, e.target.value)}
                  placeholder="https://example.com/sub"
                  className="font-mono text-xs"
                />
              </Field>
            </FieldGroup>

            <DialogFooter>
              <p role="status" className="mr-auto self-center text-xs text-muted-foreground">
                {!editName.trim() ? "Enter a profile name."
                  : !validUrl(editUrl) ? "Enter an HTTP or HTTPS address."
                  : profileSave.status === "saving" ? "Saving…"
                  : profileSave.status === "error" ? "Changes could not be saved" : "All saved"}
              </p>
              <Button type="button" variant="outline" onClick={closeEdit}>Done</Button>
            </DialogFooter>
          </div>
        </DialogContent>
      </Dialog>

      <AlertDialog
        open={pendingDelete !== null}
        onOpenChange={(open) => !open && setPendingDelete(null)}
      >
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Delete this profile?</AlertDialogTitle>
            <AlertDialogDescription>
              {pendingDelete
                ? `“${pendingDelete.name}” and its ${pendingDelete.nodes.length} servers will be removed from Lumina.`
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
            >
              Delete profile
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>

      <Dialog open={qrModal !== null} onOpenChange={(open) => !open && setQrModal(null)}>
        <DialogContent className="sm:max-w-[380px]">
          <DialogHeader>
            <DialogTitle>Share {qrModal?.name}</DialogTitle>
            <DialogDescription>
              Scan this QR code from another device to import this profile.
            </DialogDescription>
          </DialogHeader>
          {qrModal ? (
            <div className="flex flex-col items-center gap-3">
              <div
                className="rounded-lg bg-white p-2.5"
                dangerouslySetInnerHTML={{ __html: qrModal.svg }}
              />
              <div className="w-full truncate rounded-md border border-hairline bg-field px-3 py-2 font-mono text-[11px] text-muted-foreground">
                {qrModal.payload}
              </div>
              <Button
                type="button"
                variant="outline"
                size="sm"
                className="w-full"
                onClick={() => {
                  void navigator.clipboard.writeText(qrModal.payload);
                  showToast("Copied profile URI", "info");
                }}
              >
                <Copy className="size-3.5" aria-hidden="true" />
                Copy URI
              </Button>
            </div>
          ) : null}
        </DialogContent>
      </Dialog>
    </div>
  );
}
