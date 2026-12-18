import { useState } from "react";
import { Check, Copy, SlidersHorizontal } from "lucide-react";
import { formatEndpoint } from "@/lib/format";
import { useLumina } from "@/store/useLuminaStore";
import type { Setup } from "@/types/lumina";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import { Label } from "./ui/label";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from "./ui/dialog";

function validAddress(host: string) {
  if (/^\d{1,3}(\.\d{1,3}){3}$/.test(host)) {
    return host.split(".").every((part) => Number(part) <= 255 && String(Number(part)) === part);
  }
  if (!/^[a-f\d:.]+$/i.test(host) || !host.includes(":")) return false;
  try {
    return new URL(`http://[${host}]`).hostname.startsWith("[");
  } catch {
    return false;
  }
}

function EndpointEditor({ setup, close }: { setup: Setup; close: () => void }) {
  const { settings, updateSetup } = useLumina();
  const [host, setHost] = useState(setup.listenHost || "0.0.0.0");
  const [port, setPort] = useState(String(setup.mixedPort));
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const valid = validAddress(host.trim()) && /^\d+$/.test(port) && Number(port) > 0 && Number(port) <= 65535;
  const changed = host.trim() !== (setup.listenHost || "0.0.0.0") || Number(port) !== setup.mixedPort;

  return (
    <form
      className="grid gap-4"
      onSubmit={async (event) => {
        event.preventDefault();
        if (!valid || saving || !changed) return;
        setSaving(true);
        setError("");
        try {
          await updateSetup({
            ...setup,
            listenHost: host.trim(),
            mixedPort: Number(port),
            httpPort: Number(port),
          });
          close();
        } catch (err) {
          setError(err instanceof Error ? err.message : String(err));
        } finally {
          setSaving(false);
        }
      }}
    >
      <DialogHeader>
        <DialogTitle>Local endpoint</DialogTitle>
        <DialogDescription>
          SOCKS5 and HTTP share one port. Applying changes may briefly interrupt this setup.
        </DialogDescription>
      </DialogHeader>
      <div className="grid gap-2">
        <Label htmlFor="home-listen-host">Listen IP</Label>
        <Input
          id="home-listen-host"
          value={host}
          onChange={(e) => setHost(e.target.value)}
          className="font-mono"
        />
        <div className="flex gap-2">
          {["127.0.0.1", "0.0.0.0"].map((ip) => (
            <Button key={ip} type="button" size="xs" variant="outline" onClick={() => setHost(ip)}>
              {ip}
            </Button>
          ))}
        </div>
        {!settings.allowLan && (
          <p className="text-xs text-muted-foreground">
            LAN sharing is off. Only 127.0.0.1 is reachable until you enable sharing.
          </p>
        )}
      </div>
      <div className="grid gap-2">
        <Label htmlFor="home-mixed-port">SOCKS5 / HTTP port</Label>
        <Input
          id="home-mixed-port"
          inputMode="numeric"
          value={port}
          onChange={(e) => setPort(e.target.value)}
        />
      </div>
      {(!valid || error) && (
        <p role="alert" className="max-h-28 overflow-auto text-xs break-words text-danger">
          {!valid ? "Enter a valid IP and a port between 1 and 65535." : error}
        </p>
      )}
      <DialogFooter>
        <Button type="button" variant="outline" onClick={close} disabled={saving}>
          Cancel
        </Button>
        <Button type="submit" disabled={!valid || !changed || saving}>
          {saving ? "Applying…" : "Apply changes"}
        </Button>
      </DialogFooter>
    </form>
  );
}

export function LocalEndpoint() {
  const { defaultSetup, settings, showToast } = useLumina();
  const [open, setOpen] = useState(false);
  const [copied, setCopied] = useState(false);
  const host = settings.allowLan ? defaultSetup?.listenHost.trim() || "0.0.0.0" : "127.0.0.1";
  const address = formatEndpoint(host, defaultSetup?.mixedPort ?? settings.mixedPort);
  const local = formatEndpoint(
    host === "0.0.0.0" ? "127.0.0.1" : host === "::" ? "::1" : host,
    defaultSetup?.mixedPort ?? settings.mixedPort,
  );
  return (
    <div className="flex min-w-0 items-center justify-between gap-2">
      <button
        type="button"
        aria-label={`Copy local endpoint ${local}`}
        title={`Copy ${local}`}
        className="group min-w-0 text-left text-xs text-muted-foreground hover:text-foreground"
        onClick={async () => {
          try {
            await navigator.clipboard.writeText(local);
            showToast(`Copied ${local}`, "success");
            setCopied(true);
            setTimeout(() => setCopied(false), 1600);
          } catch {
            showToast("Could not copy the endpoint.", "error");
          }
        }}
      >
        SOCKS5 / HTTP
        <span className="mt-1 flex items-center gap-2 font-mono text-[13px] text-foreground">
          <span className="truncate">{address}</span>
          {copied ? (
            <Check className="size-3.5 shrink-0 text-success" />
          ) : (
            <Copy className="size-3.5 shrink-0 text-muted-foreground group-hover:text-primary-strong" />
          )}
        </span>
      </button>
      {defaultSetup && (
        <Dialog open={open} onOpenChange={setOpen}>
          <DialogTrigger asChild>
            <Button
              variant="outline"
              size="icon-sm"
              aria-label="Edit local endpoint"
              title="Edit local endpoint"
            >
              <SlidersHorizontal />
            </Button>
          </DialogTrigger>
          <DialogContent className="max-h-[90dvh] overflow-y-auto">
            <EndpointEditor key={defaultSetup.id} setup={defaultSetup} close={() => setOpen(false)} />
          </DialogContent>
        </Dialog>
      )}
    </div>
  );
}
