import { useState, type ReactNode } from "react"
import {
  Activity,
  ChartNoAxesCombined,
  ChevronsUpDown,
  Gauge,
  Plus,
  Server,
  FolderSync,
  Route,
  ScrollText,
  Search,
  Settings2,
  ArrowDown,
  ArrowUp,
  MoreHorizontal,
  Menu,
  Trash2,
  Workflow,
  type LucideIcon,
} from "lucide-react"
import { cn } from "cn"
import { Input } from "@/components/ui/input"
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover"
import { loadSavedHosts, saveSavedHosts } from "@/lib/tauri"
import type { SavedDaemonHost } from "@/types/lumina"
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupContent,
  SidebarGroupLabel,
  SidebarHeader,
  SidebarInset,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarProvider,
  useSidebar,
} from "@/components/ui/sidebar"
import { Button } from "@/components/ui/button"
import { LuminaMark } from "@/components/LuminaMark"
import { StatusChip, StatusDot } from "@/components/Status"
import { formatBytes, formatDuration, formatSpeed } from "@/lib/format"
import { useLuminaStats, useSpeedTestProgress } from "@/store/liveStore"
import { useLumina } from "@/store/useLuminaStore"
import type { NavTab } from "@/types/lumina"

interface NavEntry {
  id: NavTab
  label: string
  icon: LucideIcon
}

const NAV_GROUPS: { label: string; items: NavEntry[] }[] = [
  {
    label: "Connect",
    items: [
      { id: "home", label: "Home", icon: Gauge },
      { id: "proxies", label: "Proxies", icon: Server },
      { id: "setups", label: "Setups", icon: Workflow },
    ],
  },
  {
    label: "Library",
    items: [
      { id: "profiles", label: "Profiles", icon: FolderSync },
    ],
  },
  {
    label: "System",
    items: [
      { id: "connections", label: "Connections", icon: Activity },
      { id: "monitoring", label: "Monitoring", icon: ChartNoAxesCombined },
      { id: "routing", label: "Routing", icon: Route },
      { id: "logs", label: "Logs", icon: ScrollText },
      { id: "settings", label: "Settings", icon: Settings2 },
    ],
  },
]

const BOTTOM_NAV: NavEntry[] = [
  { id: "home", label: "Home", icon: Gauge },
  { id: "proxies", label: "Proxies", icon: Server },
  { id: "setups", label: "Setups", icon: Workflow },
  { id: "profiles", label: "Profiles", icon: FolderSync },
]

function modeLabel(mode: string): string {
  if (mode === "tun") return "TUN";
  if (mode === "proxyOnly") return "Proxy";
  return "System";
}

function NavItems({ onNavigate }: { onNavigate?: () => void }) {
  const { activeTab, setActiveTab } = useLumina();
  const { isMobile, setOpenMobile } = useSidebar();

  return (
    <>
      {NAV_GROUPS.map((group) => (
        <SidebarGroup key={group.label} className="py-0">
          <SidebarGroupLabel className="px-2.5 pb-1 text-[11px] font-medium tracking-normal text-muted-foreground">
            {group.label}
          </SidebarGroupLabel>
          <SidebarGroupContent>
            <SidebarMenu className="gap-0.5">
              {group.items.map((item) => {
                const Icon = item.icon;
                const active = activeTab === item.id;
                return (
                  <SidebarMenuItem key={item.id}>
                    <SidebarMenuButton
                      isActive={active}
                      onClick={() => {
                        setActiveTab(item.id);
                        // On a phone the sidebar is a sheet: navigating has to
                        // dismiss it, or the scrim keeps swallowing taps.
                        if (isMobile) setOpenMobile(false);
                        onNavigate?.();
                      }}
                      className={cn(
                        "h-9 gap-2.5 rounded-lg px-2.5 text-[13px] font-normal",
                        "data-[active=true]:bg-accent data-[active=true]:font-medium data-[active=true]:text-accent-foreground",
                        "text-muted-foreground hover:text-foreground",
                      )}
                    >
                      <Icon
                        className={cn(
                          "size-4 shrink-0",
                          active ? "text-primary-strong" : "text-muted-foreground",
                        )}
                        strokeWidth={1.6}
                        aria-hidden="true"
                      />
                      <span className="truncate">{item.label}</span>
                    </SidebarMenuButton>
                  </SidebarMenuItem>
                );
              })}
            </SidebarMenu>
          </SidebarGroupContent>
        </SidebarGroup>
      ))}
    </>
  );
}

function TunnelSummary() {
  const { connection, settings, setActiveTab } = useLumina();
  const stats = useLuminaStats();
  const speedTestProgress = useSpeedTestProgress();

  return (
    <div className="rounded-xl border border-hairline bg-panel p-3">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <StatusDot status={connection.status} />
          <span className="text-[12px] font-medium capitalize">
            {connection.status}
          </span>
        </div>
        <span className="rounded-full bg-muted px-1.5 py-0.5 text-[10px] font-medium text-muted-foreground">
          {modeLabel(settings.proxyMode)}
        </span>
      </div>

      <div className="mt-3 grid grid-cols-2 gap-2">
        <div>
          <div className="flex items-center gap-1 text-[10px] text-muted-foreground">
            <ArrowDown className="size-3" strokeWidth={2} aria-hidden="true" />
            <span>Down</span>
          </div>
          <div className="mt-0.5 font-mono text-[12px] tabular-nums">
            {formatSpeed(stats.downSpeed)}
          </div>
        </div>
        <div>
          <div className="flex items-center gap-1 text-[10px] text-muted-foreground">
            <ArrowUp className="size-3" strokeWidth={2} aria-hidden="true" />
            <span>Up</span>
          </div>
          <div className="mt-0.5 font-mono text-[12px] tabular-nums">
            {formatSpeed(stats.upSpeed)}
          </div>
        </div>
      </div>

      <div className="mt-3 flex items-center justify-between border-t border-hairline pt-2.5 text-[11px] tabular-nums text-muted-foreground">
        <span>{formatBytes(stats.totalDown + stats.totalUp)}</span>
        <span>{formatDuration(stats.uptimeSecs)}</span>
      </div>

      {speedTestProgress?.running && !speedTestProgress.groupId && (
        <Button
          type="button"
          variant="ghost"
          size="sm"
          onClick={() => setActiveTab("proxies")}
          className="mt-1.5 h-7 w-full justify-between px-1.5 text-[11px] font-normal text-muted-foreground"
        >
          <span>Speed test</span>
          <span className="font-mono tabular-nums text-success">
            {speedTestProgress.completed}/{speedTestProgress.total}
          </span>
        </Button>
      )}
    </div>
  );
}

function MobileTopBar() {
  const { connection, setActiveTab } = useLumina();
  const stats = useLuminaStats();
  const { toggleSidebar } = useSidebar();
  const running = connection.status === "connected";

  return (
    <header className="flex h-14 shrink-0 items-center justify-between gap-3 border-b border-hairline bg-canvas px-3 md:hidden">
      <div className="flex min-w-0 items-center gap-2.5">
        <LuminaMark className="text-foreground" />
        <span className="font-heading text-[15px] font-semibold tracking-tight">
          Lumina
        </span>
      </div>

      <div className="flex items-center gap-2">
        {running ? (
          <button
            type="button"
            onClick={() => setActiveTab("proxies")}
            className="flex items-center gap-2 font-mono text-[11px] tabular-nums text-muted-foreground"
          >
            <span className="inline-flex items-center gap-1">
              <ArrowDown className="size-3 text-success" strokeWidth={2} aria-hidden="true" />
              {formatSpeed(stats.downSpeed)}
            </span>
            <span className="inline-flex items-center gap-1">
              <ArrowUp className="size-3" strokeWidth={2} aria-hidden="true" />
              {formatSpeed(stats.upSpeed)}
            </span>
          </button>
        ) : (
          <StatusChip status={connection.status} />
        )}
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          aria-label="Open navigation"
          onClick={toggleSidebar}
          className="text-muted-foreground hover:text-foreground"
        >
          <Menu className="size-4" aria-hidden="true" />
        </Button>
      </div>
    </header>
  );
}

function MobileBottomBar() {
  const { activeTab, setActiveTab } = useLumina();
  const { toggleSidebar } = useSidebar();

  return (
    <nav
      className="flex shrink-0 items-stretch gap-2 border-t border-hairline bg-canvas px-1 pb-[env(safe-area-inset-bottom)] md:hidden"
      aria-label="Primary navigation"
    >
      {BOTTOM_NAV.map((item) => {
        const Icon = item.icon;
        const active = activeTab === item.id;
        return (
          <button
            key={item.id}
            type="button"
            aria-current={active ? "page" : undefined}
            onClick={() => setActiveTab(item.id)}
            className={cn(
              "flex min-h-[58px] flex-1 flex-col items-center justify-center gap-1 px-1 text-[10px] transition-colors",
              active
                ? "font-medium text-primary-strong"
                : "text-muted-foreground hover:text-foreground",
            )}
          >
            <Icon className="size-[18px]" strokeWidth={active ? 1.9 : 1.6} aria-hidden="true" />
            <span className="w-full truncate text-center leading-none">
              {item.label}
            </span>
          </button>
        );
      })}

      <button
        type="button"
        onClick={toggleSidebar}
        aria-label="Open the rest of the navigation"
        className="flex min-h-[58px] flex-1 flex-col items-center justify-center gap-1 px-1 text-[10px] font-normal text-muted-foreground transition-colors hover:text-foreground"
      >
        <MoreHorizontal className="size-[18px]" strokeWidth={1.6} aria-hidden="true" />
        <span className="w-full truncate text-center leading-none">More</span>
      </button>
    </nav>
  );
}

function HostSwitcher() {
  const { serverUrl, updateServerUrl, showToast } = useLumina();
  const [hosts, setHosts] = useState<SavedDaemonHost[]>(() => loadSavedHosts());
  const [open, setOpen] = useState(false);
  const [name, setName] = useState("");
  const [url, setUrl] = useState("");

  const activeHost = hosts.find((h) => h.url === serverUrl);

  const handleAdd = (e: React.FormEvent) => {
    e.preventDefault();
    const cleanUrl = url.trim().replace(/\/+$/, "");
    if (!cleanUrl) return;
    const next: SavedDaemonHost[] = [
      ...hosts,
      {
        id: crypto.randomUUID(),
        name: name.trim() || cleanUrl,
        url: cleanUrl,
      },
    ];
    setHosts(next);
    saveSavedHosts(next);
    setName("");
    setUrl("");
    void updateServerUrl(cleanUrl);
    setOpen(false);
    showToast(`Switched daemon to ${cleanUrl}`, "success");
  };

  const handleDelete = (id: string) => {
    const next = hosts.filter((h) => h.id !== id);
    setHosts(next);
    saveSavedHosts(next);
  };

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button
          type="button"
          className="flex w-full items-center justify-between gap-2 rounded-lg border border-hairline bg-panel px-2.5 py-1.5 text-left text-[11px] transition-colors hover:bg-accent"
        >
          <div className="min-w-0">
            <div className="truncate font-medium text-foreground">
              {activeHost?.name ?? "Custom daemon"}
            </div>
            <div className="truncate font-mono text-[10px] text-muted-foreground">
              {serverUrl}
            </div>
          </div>
          <ChevronsUpDown className="size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
        </button>
      </PopoverTrigger>
      <PopoverContent side="top" align="start" className="w-72 space-y-3 p-3">
        <div className="text-[11px] font-medium text-muted-foreground">
          Saved luminad hosts
        </div>
        <div className="space-y-1">
          {hosts.map((h) => {
            const active = h.url === serverUrl;
            return (
              <div
                key={h.id}
                className={cn(
                  "flex items-center justify-between gap-2 rounded-md px-2 py-1.5 text-[12px]",
                  active ? "bg-accent text-accent-foreground" : "hover:bg-muted"
                )}
              >
                <button
                  type="button"
                  className="min-w-0 flex-1 text-left"
                  onClick={() => {
                    void updateServerUrl(h.url);
                    setOpen(false);
                  }}
                >
                  <div className="truncate font-medium">{h.name}</div>
                  <div className="truncate font-mono text-[10px] text-muted-foreground">
                    {h.url}
                  </div>
                </button>
                {h.id !== "local" && (
                  <button
                    type="button"
                    aria-label={`Remove ${h.name}`}
                    onClick={() => handleDelete(h.id)}
                    className="text-muted-foreground hover:text-danger"
                  >
                    <Trash2 className="size-3.5" aria-hidden="true" />
                  </button>
                )}
              </div>
            );
          })}
        </div>
        <form onSubmit={handleAdd} className="space-y-2 border-t border-hairline pt-2">
          <Input
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="Label (e.g. Home Router)"
            className="h-7 text-[11px]"
          />
          <div className="flex gap-1.5">
            <Input
              value={url}
              onChange={(e) => setUrl(e.target.value)}
              placeholder="http://192.168.1.1:17420"
              className="h-7 font-mono text-[11px]"
            />
            <Button type="submit" size="icon-sm" aria-label="Add host">
              <Plus className="size-3.5" aria-hidden="true" />
            </Button>
          </div>
        </form>
      </PopoverContent>
    </Popover>
  );
}

export function AppShell({ children }: { children: ReactNode }) {
  return (
    <SidebarProvider
      className="h-[100dvh] overflow-hidden"
      style={{ "--sidebar-width": "264px" } as React.CSSProperties}
    >
      <Sidebar
        collapsible="offcanvas"
        className="border-r border-hairline bg-rail text-rail-foreground"
      >
        <SidebarHeader className="h-14 justify-center border-b border-hairline px-4">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2.5">
              <LuminaMark className="text-foreground" />
              <span className="font-heading text-[15px] font-semibold tracking-tight">
                Lumina
              </span>
            </div>
            <button
              type="button"
              onClick={() =>
                window.dispatchEvent(new Event("lumina-open-command-palette"))
              }
              aria-label="Open command palette"
              className="inline-flex items-center gap-1.5 rounded-md border border-hairline bg-panel px-2 py-1 text-[11px] text-muted-foreground transition-colors hover:text-foreground"
            >
              <Search className="size-3" aria-hidden="true" />
              <span className="font-mono text-[10px]">Ctrl K</span>
            </button>
          </div>
        </SidebarHeader>

        <SidebarContent className="flex flex-col gap-4 px-2 py-4">
          <NavItems />
        </SidebarContent>

        <SidebarFooter className="gap-2 px-3 pb-3">
          <HostSwitcher />
          <TunnelSummary />
        </SidebarFooter>
      </Sidebar>

      <SidebarInset className="min-w-0 overflow-hidden bg-canvas">
        <MobileTopBar />
        <div className="min-h-0 flex-1 overflow-hidden">{children}</div>
        <MobileBottomBar />
      </SidebarInset>
    </SidebarProvider>
  );
}
