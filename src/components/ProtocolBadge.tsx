import { cn } from "cn"
import type { ProxyProtocol } from "@/types/lumina"

const PROTOCOL_LABELS: Record<ProxyProtocol, string> = {
  vless: "VLESS",
  vmess: "VMess",
  trojan: "Trojan",
  shadowsocks: "Shadowsocks",
  hysteria2: "Hysteria2",
  tuic: "TUIC",
  wireguard: "WireGuard",
};

export function protocolLabel(protocol: string): string {
  return PROTOCOL_LABELS[protocol as ProxyProtocol] ?? protocol;
}

interface ProtocolBadgeProps {
  protocol: string
  className?: string
}

/**
 * A protocol chip. The shade steps down from the accent so the list of chips
 * reads as one family rather than a row of competing colours.
 */
export function ProtocolBadge({ protocol, className }: ProtocolBadgeProps) {
  return (
    <span
      className={cn(
        "inline-flex h-[18px] shrink-0 items-center rounded-[5px] border border-hairline bg-muted px-1.5 text-[10px] font-medium tracking-wide text-muted-foreground",
        className,
      )}
    >
      {protocolLabel(protocol)}
    </span>
  );
}
