import { useCallback, useEffect, useState } from "react"
import { Copy, RefreshCw } from "lucide-react"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Switch } from "@/components/ui/switch"
import { useLumina } from "@/store/useLuminaStore"
import type { LanShareInfo } from "@/types/lumina"

export function LanShareModal({
  open,
  onOpenChange,
  setupId,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  setupId?: string;
}) {
  const { getLanShareInfo, saveSettings, setups, updateSetup, showToast } = useLumina();
  const [info, setInfo] = useState<LanShareInfo | null>(null);
  const [qrSvg, setQrSvg] = useState<string>("");
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    try {
      const data = await getLanShareInfo(setupId);
      setInfo(data);
      // The library is only needed when the code is drawn, so it is not
      // part of the bundle that every start of the app loads.
      const { default: QRCode } = await import("qrcode");
      const svg = await QRCode.toString(data.socksUri, {
        type: "svg",
        margin: 4,
        width: 160,
      });
      setQrSvg(svg);
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "error");
    }
  }, [getLanShareInfo, setupId, showToast]);

  useEffect(() => {
    if (open) {
      void load();
    }
  }, [open, load]);

  const handleToggleLan = async (enabled: boolean) => {
    setBusy(true);
    try {
      await saveSettings({
        allowLan: enabled,
        proxyListenHost: enabled ? "0.0.0.0" : "127.0.0.1",
      });
      const targetSetup =
        setups.find((s) => s.id === (setupId ?? info?.setupId)) ?? null;
      if (targetSetup) {
        await updateSetup({
          ...targetSetup,
          listenHost: enabled ? "0.0.0.0" : "127.0.0.1",
        });
      }
      await load();
      showToast(
        enabled ? "LAN gateway enabled on 0.0.0.0" : "LAN gateway disabled",
        "success"
      );
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "error");
    } finally {
      setBusy(false);
    }
  };

  const copyUri = async (uri: string, label: string) => {
    try {
      await navigator.clipboard.writeText(uri);
      showToast(`Copied ${label} URI`, "info");
    } catch {
      showToast("Could not copy the address.", "error");
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-[480px]">
        <DialogHeader>
          <DialogTitle>Share on LAN</DialogTitle>
          <DialogDescription>
            Expose this setup on your local network so phones or other devices can route through it.
          </DialogDescription>
        </DialogHeader>

        {info ? (
          <div className="flex flex-col gap-4">
            <div className="flex items-center justify-between rounded-lg border border-hairline bg-panel px-4 py-3">
              <div>
                <div className="text-[13px] font-medium">
                  Expose on LAN (0.0.0.0)
                </div>
                <div className="text-[11px] text-muted-foreground">
                  {info.setupName} · listening on {info.listenHost}
                </div>
              </div>
              <Switch
                checked={info.allowLan}
                disabled={busy}
                onCheckedChange={(v) => void handleToggleLan(v)}
                aria-label="Expose on LAN"
              />
            </div>

            {qrSvg ? (
              <div className="flex flex-col items-center gap-2 rounded-lg border border-hairline bg-card p-4">
                <div
                  className="overflow-hidden rounded-md"
                  dangerouslySetInnerHTML={{ __html: qrSvg }}
                />
                <div className="font-mono text-[11px] text-muted-foreground">
                  {info.socksUri}
                </div>
              </div>
            ) : null}

            <div className="space-y-2">
              <div className="flex items-center justify-between gap-2 rounded-lg border border-hairline bg-field px-3 py-2">
                <div className="min-w-0">
                  <div className="text-[10px] font-medium text-muted-foreground">
                    SOCKS5 / Mixed
                  </div>
                  <div className="truncate font-mono text-[12px]">
                    {info.socksUri}
                  </div>
                </div>
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-sm"
                  aria-label="Copy SOCKS5 URI"
                  onClick={() => copyUri(info.socksUri, "SOCKS5")}
                >
                  <Copy className="size-3.5" aria-hidden="true" />
                </Button>
              </div>

              <div className="flex items-center justify-between gap-2 rounded-lg border border-hairline bg-field px-3 py-2">
                <div className="min-w-0">
                  <div className="text-[10px] font-medium text-muted-foreground">
                    HTTP Proxy
                  </div>
                  <div className="truncate font-mono text-[12px]">
                    {info.httpUri}
                  </div>
                </div>
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-sm"
                  aria-label="Copy HTTP URI"
                  onClick={() => copyUri(info.httpUri, "HTTP")}
                >
                  <Copy className="size-3.5" aria-hidden="true" />
                </Button>
              </div>
            </div>

            <div className="flex justify-end">
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={() => void load()}
              >
                <RefreshCw className="size-3.5" aria-hidden="true" />
                Refresh
              </Button>
            </div>
          </div>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
