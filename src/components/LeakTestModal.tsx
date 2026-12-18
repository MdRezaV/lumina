import { useCallback, useEffect, useState } from "react"
import { RefreshCw, ShieldAlert, ShieldCheck } from "lucide-react"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { useLumina } from "@/store/useLuminaStore"
import type { LeakTestResult } from "@/types/lumina"

async function probeWebRtcCandidates(): Promise<string[]> {
  if (typeof window === "undefined" || typeof RTCPeerConnection === "undefined") {
    return [];
  }
  return new Promise((resolve) => {
    const found = new Set<string>();
    let pc: RTCPeerConnection | null = null;
    const finish = () => {
      try {
        pc?.close();
      } catch {
        // ignore
      }
      resolve([...found]);
    };
    const timer = setTimeout(finish, 1800);
    try {
      pc = new RTCPeerConnection({
        iceServers: [{ urls: "stun:stun.l.google.com:19302" }],
      });
      pc.createDataChannel("probe");
      pc.onicecandidate = (ev) => {
        const cand = ev.candidate?.candidate;
        if (!cand) return;
        const match = cand.match(
          /(\d{1,3}(?:\.\d{1,3}){3}|[0-9a-fA-F:]{6,})\s+\d+\s+typ\s+(\w+)/
        );
        if (match) {
          found.add(`${match[1]} (${match[2]})`);
        }
      };
      void pc
        .createOffer()
        .then((offer) => pc?.setLocalDescription(offer))
        .catch(() => {
          clearTimeout(timer);
          finish();
        });
    } catch {
      clearTimeout(timer);
      finish();
    }
  });
}

export function LeakTestModal({
  open,
  onOpenChange,
  setupId,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  setupId?: string;
}) {
  const { runLeakTest } = useLumina();
  const [running, setRunning] = useState(false);
  const [result, setResult] = useState<LeakTestResult | null>(null);
  const [webrtcCandidates, setWebrtcCandidates] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);

  const runTest = useCallback(async () => {
    setRunning(true);
    setError(null);
    try {
      const [res, rtc] = await Promise.all([
        runLeakTest(setupId),
        probeWebRtcCandidates(),
      ]);
      setResult(res);
      setWebrtcCandidates(rtc);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setRunning(false);
    }
  }, [runLeakTest, setupId]);

  useEffect(() => {
    if (open) {
      void runTest();
    }
  }, [open, runTest]);

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-[540px]">
        <DialogHeader>
          <DialogTitle>IP, DNS &amp; WebRTC leak test</DialogTitle>
          <DialogDescription>
            Compares your direct egress IP against the tunnel proxy and checks DNS and WebRTC exposure.
          </DialogDescription>
        </DialogHeader>

        <div className="flex flex-col gap-4">
          {error ? (
            <div className="rounded-lg border border-danger/30 bg-danger-soft px-3.5 py-2.5 text-[12px] text-danger">
              {error}
            </div>
          ) : null}

          {result ? (
            <>
              <div className="flex items-center justify-between rounded-lg border border-hairline bg-panel px-4 py-3">
                <div className="flex items-center gap-2.5">
                  {result.ipChanged ? (
                    <ShieldCheck className="size-5 text-success" aria-hidden="true" />
                  ) : (
                    <ShieldAlert className="size-5 text-warning" aria-hidden="true" />
                  )}
                  <div>
                    <div className="text-[13px] font-medium">
                      {result.ipChanged
                        ? "Tunnel egress IP differs from direct IP"
                        : "Tunnel IP matches direct IP or proxy is unreachable"}
                    </div>
                    <div className="text-[11px] text-muted-foreground">
                      {result.tunMode ? "TUN mode active" : "Proxy / system proxy mode"}
                      {result.fakeIp ? " · Fake-IP enabled" : ""}
                    </div>
                  </div>
                </div>
                <Badge variant={result.ipChanged ? "default" : "destructive"}>
                  {result.ipChanged ? "Protected" : "Check"}
                </Badge>
              </div>

              <div className="grid gap-3 sm:grid-cols-2">
                <div className="rounded-lg border border-hairline bg-card p-3.5">
                  <div className="text-[11px] font-medium text-muted-foreground">
                    Via tunnel proxy
                  </div>
                  <div className="mt-1 font-mono text-[14px] font-semibold">
                    {result.proxied.ip ?? result.proxied.error ?? "Unavailable"}
                  </div>
                  <div className="mt-1 text-[11px] text-muted-foreground">
                    {[result.proxied.country, result.proxied.org]
                      .filter(Boolean)
                      .join(" · ") || "-"}
                  </div>
                </div>

                <div className="rounded-lg border border-hairline bg-card p-3.5">
                  <div className="text-[11px] font-medium text-muted-foreground">
                    Direct (ISP)
                  </div>
                  <div className="mt-1 font-mono text-[14px] font-semibold">
                    {result.direct.ip ?? result.direct.error ?? "Unavailable"}
                  </div>
                  <div className="mt-1 text-[11px] text-muted-foreground">
                    {[result.direct.country, result.direct.org]
                      .filter(Boolean)
                      .join(" · ") || "-"}
                  </div>
                </div>
              </div>

              <div className="space-y-2 rounded-lg border border-hairline bg-card p-3.5">
                <div className="text-[12px] font-medium">DNS configuration</div>
                <div className="grid gap-1 text-[11px] text-muted-foreground">
                  <div className="flex justify-between gap-2">
                    <span>Remote DNS</span>
                    <span className="truncate font-mono text-foreground">
                      {result.remoteDns}
                    </span>
                  </div>
                  <div className="flex justify-between gap-2">
                    <span>Direct DNS</span>
                    <span className="truncate font-mono text-foreground">
                      {result.directDns}
                    </span>
                  </div>
                  <div className="flex justify-between gap-2">
                    <span>Host resolvers</span>
                    <span className="truncate font-mono text-foreground">
                      {result.dnsServers.length > 0
                        ? result.dnsServers.join(", ")
                        : "None detected"}
                    </span>
                  </div>
                </div>
              </div>

              <div className="space-y-1.5 rounded-lg border border-hairline bg-card p-3.5">
                <div className="text-[12px] font-medium">WebRTC ICE candidates</div>
                {webrtcCandidates.length === 0 ? (
                  <div className="text-[11px] text-muted-foreground">
                    No public or local ICE candidates exposed.
                  </div>
                ) : (
                  <div className="flex flex-wrap gap-1.5">
                    {webrtcCandidates.map((c) => (
                      <Badge key={c} variant="outline" className="font-mono text-[10px]">
                        {c}
                      </Badge>
                    ))}
                  </div>
                )}
              </div>
            </>
          ) : null}

          <div className="flex justify-end">
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => void runTest()}
              disabled={running}
            >
              <RefreshCw
                className={running ? "size-3.5 animate-spin" : "size-3.5"}
                aria-hidden="true"
              />
              {running ? "Testing..." : "Re-run test"}
            </Button>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}
