import React, { useCallback, useEffect, useState } from "react"
import {
  AlertCircle,
  ClipboardPaste,
  FileUp,
  Link2,
  Loader2,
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

type ImportTab = "url" | "paste" | "file";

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
