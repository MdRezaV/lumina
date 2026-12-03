import React, { useCallback, useEffect, useState } from "react";
import {
  AlertCircle,
  ClipboardPaste,
  FileUp,
  Link2,
  Loader2,
  X,
} from "lucide-react";
import { useLumina } from "../store/useLuminaStore";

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

  const close = useCallback(() => {
    if (submitting) return;
    setAddModalOpen(false);
    setName("");
    setUrl("");
    setContent("");
    setError(null);
  }, [submitting, setAddModalOpen]);

  useEffect(() => {
    if (!addModalOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [addModalOpen, close]);

  if (!addModalOpen) return null;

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
      setError("Could not read clipboard. Please paste manually.");
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 backdrop-blur-sm p-4"
      onClick={(e) => {
        if (e.target === e.currentTarget) close();
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="add-profile-title"
        className="surface-card w-full max-w-lg rounded-2xl shadow-2xl overflow-hidden"
      >
        <div className="flex items-center justify-between px-5 py-4 border-b border-[var(--border-subtle)]">
          <h2
            id="add-profile-title"
            className="text-base font-semibold text-[var(--text-primary)]"
          >
            Add Profile
          </h2>
          <button
            type="button"
            aria-label="Close modal"
            onClick={close}
            className="p-1.5 rounded-lg text-[var(--text-muted)] hover:text-[var(--text-primary)] interactive-hover cursor-pointer"
          >
            <X className="w-4 h-4" aria-hidden="true" />
          </button>
        </div>

        <div className="px-5 pt-4">
          <div className="grid grid-cols-3 gap-1.5 p-1 rounded-xl bg-[var(--bg-app)] border border-[var(--border-subtle)]">
            {[
              { id: "url" as const, label: "Subscription URL", icon: Link2 },
              { id: "paste" as const, label: "Paste URI / B64", icon: ClipboardPaste },
              { id: "file" as const, label: "Import File", icon: FileUp },
            ].map((item) => {
              const Icon = item.icon;
              const active = tab === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => {
                    setTab(item.id);
                    setError(null);
                  }}
                  className={`flex items-center justify-center gap-1.5 py-2 px-2 rounded-lg text-xs font-medium transition-colors cursor-pointer ${
                    active
                      ? "bg-[var(--accent)] text-white"
                      : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  }`}
                >
                  <Icon className="w-3.5 h-3.5" aria-hidden="true" />
                  <span>{item.label}</span>
                </button>
              );
            })}
          </div>
        </div>

        <form onSubmit={handleSubmit} className="p-5 space-y-4">
          {error && (
            <div
              role="alert"
              className="flex items-start gap-2 px-3.5 py-2.5 rounded-xl bg-rose-500/12 border border-rose-500/30 text-xs text-rose-400"
            >
              <AlertCircle className="w-4 h-4 shrink-0 mt-0.5" aria-hidden="true" />
              <span>{error}</span>
            </div>
          )}

          <div className="space-y-1.5">
            <label
              htmlFor="profile-name-input"
              className="text-xs font-medium text-[var(--text-secondary)]"
            >
              Profile Name (optional)
            </label>
            <input
              id="profile-name-input"
              type="text"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="e.g. Primary Server"
              className="surface-input w-full px-3.5 py-2.5 rounded-xl text-sm placeholder:text-[var(--text-muted)] focus:outline-none"
            />
          </div>

          {tab === "url" && (
            <div className="space-y-1.5">
              <label
                htmlFor="profile-url-input"
                className="text-xs font-medium text-[var(--text-secondary)]"
              >
                Subscription URL
              </label>
              <input
                id="profile-url-input"
                type="url"
                required
                value={url}
                onChange={(e) => setUrl(e.target.value)}
                placeholder="https://example.com/sub/..."
                className="surface-input w-full px-3.5 py-2.5 rounded-xl text-sm placeholder:text-[var(--text-muted)] focus:outline-none"
              />
            </div>
          )}

          {tab === "paste" && (
            <div className="space-y-1.5">
              <div className="flex items-center justify-between">
                <label
                  htmlFor="profile-paste-input"
                  className="text-xs font-medium text-[var(--text-secondary)]"
                >
                  Links (vless://, vmess://, trojan://, ss://, hy2://, tuic://) or Base64
                </label>
                <button
                  type="button"
                  onClick={handlePasteClipboard}
                  className="text-[11px] font-medium text-[var(--accent)] hover:underline cursor-pointer"
                >
                  Paste clipboard
                </button>
              </div>
              <textarea
                id="profile-paste-input"
                required
                rows={5}
                value={content}
                onChange={(e) => setContent(e.target.value)}
                placeholder="vless://...&#10;vmess://..."
                className="surface-input w-full px-3.5 py-2.5 rounded-xl text-xs font-mono placeholder:text-[var(--text-muted)] focus:outline-none"
              />
            </div>
          )}

          {tab === "file" && (
            <div className="space-y-2">
              <label
                htmlFor="profile-file-input"
                className="text-xs font-medium text-[var(--text-secondary)]"
              >
                Choose Subscription / URI Text File
              </label>
              <input
                id="profile-file-input"
                type="file"
                accept=".txt,.conf,.sub,*/*"
                onChange={handleFileChange}
                className="block w-full text-xs text-[var(--text-secondary)] file:mr-3 file:py-2 file:px-3.5 file:rounded-lg file:border-0 file:text-xs file:font-medium file:bg-[var(--accent-soft)] file:text-[var(--accent)] hover:file:opacity-90 cursor-pointer"
              />
              {content && (
                <div className="text-xs text-emerald-500">
                  Loaded {content.length} characters from file.
                </div>
              )}
            </div>
          )}

          <div className="flex items-center justify-end gap-2.5 pt-2">
            <button
              type="button"
              onClick={close}
              className="px-4 py-2 rounded-xl text-xs font-medium text-[var(--text-secondary)] interactive-hover cursor-pointer"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={submitting || (tab === "file" && !content)}
              className="flex items-center gap-2 px-4 py-2 rounded-xl text-xs font-semibold bg-[var(--accent)] text-white hover:opacity-95 disabled:opacity-50 cursor-pointer"
            >
              {submitting && <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />}
              <span>{submitting ? "Importing..." : "Import Profile"}</span>
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
