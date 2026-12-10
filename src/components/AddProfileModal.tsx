import React, { useCallback, useEffect, useState } from "react"
import {
  AlertCircle,
  ClipboardPaste,
  FileUp,
  Link2,
  Loader2,
  QrCode,
} from "lucide-react"
import { Button } from "../components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "../components/ui/dialog"
import { Field, FieldLabel } from "../components/ui/field"
import { Input } from "../components/ui/input"
import { Textarea } from "../components/ui/textarea"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "../components/ui/tabs"
import { useLumina } from "../store/useLuminaStore";
import { useFocusRestore } from "../hooks/useFocusRestore";

type ImportTab = "url" | "paste" | "file" | "qr";

export function AddProfileModal() {
  const {
    addModalOpen,
    setAddModalOpen,
    addProfileFromUrl,
    addProfileFromContent,
  } = useLumina();
  const [tab, setTab] = useState<ImportTab>("url");
  const [name, setName] = useState("");
  const [url, setUrl] = useState("");
  const [content, setContent] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const restoreFocus = useFocusRestore(addModalOpen);

  const close = useCallback(() => {
    if (submitting) return;
    setAddModalOpen(false);
    setName("");
    setUrl("");
    setContent("");
    setError(null);
    restoreFocus();
  }, [submitting, setAddModalOpen, restoreFocus]);

  useEffect(() => {
    if (!addModalOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [addModalOpen, close]);

  useEffect(() => {
    const onPrefill = (e: Event) => {
      const detail = (e as CustomEvent<{ url?: string; name?: string }>).detail;
      if (detail?.url) {
        setTab("url");
        setUrl(detail.url);
      }
      if (detail?.name) {
        setName(detail.name);
      }
      setError(null);
    };
    window.addEventListener("lumina-prefill-profile", onPrefill);
    return () => window.removeEventListener("lumina-prefill-profile", onPrefill);
  }, []);

  const handleQrFileChange = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    setError(null);
    try {
      const bitmap = await createImageBitmap(file);
      const canvas = document.createElement("canvas");
      canvas.width = bitmap.width;
      canvas.height = bitmap.height;
      const ctx = canvas.getContext("2d");
      if (!ctx) throw new Error("Canvas 2D context unavailable");
      ctx.drawImage(bitmap, 0, 0);
      const imgData = ctx.getImageData(0, 0, canvas.width, canvas.height);
      // The decoder is only needed when a QR image is picked, so it is
      // loaded on demand instead of weighing down the main bundle.
      const { default: jsQR } = await import("jsqr");
      const decoded = jsQR(imgData.data, imgData.width, imgData.height);
      if (!decoded?.data) {
        throw new Error("No QR code found in the selected image.");
      }
      const text = decoded.data.trim();
      if (/^https?:\/\//i.test(text)) {
        setUrl(text);
        setTab("url");
      } else {
        setContent(text);
        setTab("paste");
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  // The dialog stays mounted while it is closed: unmounting the whole tree
  // is what stopped Radix from putting the focus back on the trigger.

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setSubmitting(true);
    try {
      if (tab === "url") {
        await addProfileFromUrl(name, url);
      } else {
        await addProfileFromContent(name, content);
      }
      setAddModalOpen(false);
      setName("");
      setUrl("");
      setContent("");
      restoreFocus();
    } catch (err) {
      setError(String(err));
    } finally {
      setSubmitting(false);
    }
  };

  const handleFileChange = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    // The input only reports a change when its value changes, so the same
    // file can be picked twice.
    e.target.value = "";
    if (!file) return;
    const text = await file.text();
    setContent(text);
    setError(null);
    if (!name.trim()) {
      setName(file.name.replace(/\.[^.]+$/, ""));
    }
  };

  const handlePasteClipboard = async () => {
    try {
      const text = await navigator.clipboard.readText();
      if (text) {
        setContent(text);
        setError(null);
      }
    } catch {
      setError("Could not read the clipboard; paste manually");
    }
  };

  return (
    <Dialog open={addModalOpen} onOpenChange={(open) => !open && close()}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>Add a profile</DialogTitle>
          <DialogDescription>
            Import a subscription or paste proxy links. Lumina reads VLESS,
            VMess, Trojan, Shadowsocks, Hysteria2 and TUIC.
          </DialogDescription>
        </DialogHeader>

        <form onSubmit={handleSubmit} className="flex flex-col gap-5">
          <Tabs
            value={tab}
            onValueChange={(value) => {
              setTab(value as ImportTab);
              setError(null);
            }}
          >
            <TabsList className="w-full">
              <TabsTrigger value="url" className="flex-1">
                <Link2 data-icon="inline-start" />
                Address
              </TabsTrigger>
              <TabsTrigger value="paste" className="flex-1">
                <ClipboardPaste data-icon="inline-start" />
                Paste
              </TabsTrigger>
              <TabsTrigger value="file" className="flex-1">
                <FileUp data-icon="inline-start" />
                File
              </TabsTrigger>
              <TabsTrigger value="qr" className="flex-1">
                <QrCode data-icon="inline-start" />
                QR image
              </TabsTrigger>
            </TabsList>

            <TabsContent value="url" className="mt-4">
              <Field>
                <FieldLabel htmlFor="profile-url-input">Subscription address</FieldLabel>
                <Input
                  id="profile-url-input"
                  type="url"
                  required
                  value={url}
                  onChange={(e) => setUrl(e.target.value)}
                  placeholder="https://example.com/sub"
                  className="font-mono text-xs"
                />
              </Field>
            </TabsContent>

            <TabsContent value="paste" className="mt-4">
              <Field>
                <div className="flex items-center justify-between gap-2">
                  <FieldLabel htmlFor="profile-paste-input">
                    Links, Base64 or sing-box JSON
                  </FieldLabel>
                  <button
                    type="button"
                    onClick={handlePasteClipboard}
                    className="text-[12px] font-medium text-muted-foreground transition-colors hover:text-foreground"
                  >
                    Paste from the clipboard
                  </button>
                </div>
                <Textarea
                  id="profile-paste-input"
                  required
                  rows={6}
                  value={content}
                  onChange={(e) => setContent(e.target.value)}
                  placeholder="vless://..."
                  className="font-mono text-xs"
                />
              </Field>
            </TabsContent>

            <TabsContent value="file" className="mt-4">
              <Field>
                <FieldLabel htmlFor="profile-file-input">
                  Subscription or JSON file
                </FieldLabel>
                <input
                  id="profile-file-input"
                  type="file"
                  accept=".txt,.conf,.sub,.json,*/*"
                  onChange={handleFileChange}
                  className="block w-full cursor-pointer text-[12px] text-muted-foreground file:mr-3 file:rounded-lg file:border file:border-hairline file:bg-field file:px-3 file:py-2 file:text-[12px] file:font-medium file:text-foreground"
                />
                {content && (
                  <p className="text-[12px] text-success">
                    Loaded {content.length} characters
                  </p>
                )}
              </Field>
            </TabsContent>

            <TabsContent value="qr" className="mt-4">
              <Field>
                <FieldLabel htmlFor="profile-qr-input">
                  Upload QR code image (.png, .jpg, .webp)
                </FieldLabel>
                <input
                  id="profile-qr-input"
                  type="file"
                  accept="image/*"
                  onChange={(e) => void handleQrFileChange(e)}
                  className="block w-full cursor-pointer text-[12px] text-muted-foreground file:mr-3 file:rounded-lg file:border file:border-hairline file:bg-field file:px-3 file:py-2 file:text-[12px] file:font-medium file:text-foreground"
                />
                <p className="text-[11px] text-muted-foreground">
                  Decoded QR content automatically populates the Address or Paste tab.
                </p>
              </Field>
            </TabsContent>
          </Tabs>

          <Field>
            <FieldLabel htmlFor="profile-name-input">Name (optional)</FieldLabel>
            <Input
              id="profile-name-input"
              type="text"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="Primary server"
            />
          </Field>

          {error && (
            <div
              role="alert"
              className="flex items-start gap-2 rounded-lg border border-destructive/30 bg-destructive/10 px-3 py-2.5 text-[13px] text-destructive"
            >
              <AlertCircle
                className="mt-0.5 size-4 shrink-0"
                strokeWidth={1.6}
                aria-hidden="true"
              />
              <span>{error}</span>
            </div>
          )}

          <DialogFooter>
            <Button type="button" variant="ghost" onClick={close}>
              Cancel
            </Button>
            <Button
              type="submit"
              disabled={submitting || (tab === "file" && !content)}
            >
              {submitting && (
                <Loader2 className="animate-spin" data-icon="inline-start" />
              )}
              {submitting ? "Importing" : "Import"}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
