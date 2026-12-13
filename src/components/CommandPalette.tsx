import { useEffect, useMemo, useState } from "react"
import {
  Activity,
  ChartNoAxesCombined,
  FolderSync,
  Gauge,
  Layers,
  Play,
  RefreshCw,
  Route,
  ScrollText,
  Server,
  Settings2,
  Square,
  Trash2,
  Workflow,
  Zap,
} from "lucide-react"
import {
  CommandDialog,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  CommandSeparator,
  CommandShortcut,
} from "@/components/ui/command"
import { useLumina } from "@/store/useLuminaStore"
import type { NavTab } from "@/types/lumina"

const NAV_COMMANDS: { id: NavTab; label: string; icon: typeof Gauge }[] = [
  { id: "home", label: "Home", icon: Gauge },
  { id: "proxies", label: "Proxies", icon: Server },
  { id: "setups", label: "Setups & Canvas", icon: Workflow },
  { id: "profiles", label: "Profiles", icon: FolderSync },
  { id: "connections", label: "Connections", icon: Activity },
  { id: "monitoring", label: "Monitoring", icon: ChartNoAxesCombined },
  { id: "routing", label: "Routing", icon: Route },
  { id: "logs", label: "Logs", icon: ScrollText },
  { id: "settings", label: "Settings", icon: Settings2 },
];

export function CommandPalette() {
  const {
    connection,
    setActiveTab,
    toggleConnect,
    setups,
    connectSetup,
    disconnectSetup,
    groups,
    setActiveGroup,
    activeProfile,
    selectProxyNode,
    testAllLatencies,
    updateProfileSubscription,
    clearLogs,
    showToast,
  } = useLumina();

  const [open, setOpen] = useState(false);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setOpen((prev) => !prev);
      }
    };
    const onCustomOpen = () => setOpen(true);
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("lumina-open-command-palette", onCustomOpen);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("lumina-open-command-palette", onCustomOpen);
    };
  }, []);

  const isConnected =
    connection.status === "connected" || connection.status === "connecting";

  const nodes = useMemo(
    () => (activeProfile?.nodes ?? []).slice(0, 60),
    [activeProfile]
  );

  const runAndClose = (fn: () => void | Promise<unknown>) => {
    setOpen(false);
    void Promise.resolve(fn()).catch((err) =>
      showToast(err instanceof Error ? err.message : String(err), "error")
    );
  };

  return (
    <CommandDialog
      open={open}
      onOpenChange={setOpen}
      title="Command palette"
      description="Jump to a page, toggle a setup, or switch the active server."
    >
      <CommandInput placeholder="Type a command, page, setup, or server..." />
      <CommandList>
        <CommandEmpty>No matching commands.</CommandEmpty>

        <CommandGroup heading="Actions">
          <CommandItem onSelect={() => runAndClose(() => toggleConnect())}>
            {isConnected ? (
              <Square className="size-4" aria-hidden="true" />
            ) : (
              <Play className="size-4" aria-hidden="true" />
            )}
            <span>{isConnected ? "Disconnect tunnel" : "Connect tunnel"}</span>
            <CommandShortcut>Default</CommandShortcut>
          </CommandItem>

          {activeProfile && (
            <CommandItem
              onSelect={() =>
                runAndClose(() => testAllLatencies(activeProfile.id))
              }
            >
              <Zap className="size-4" aria-hidden="true" />
              <span>Ping all servers ({activeProfile.name})</span>
            </CommandItem>
          )}

          {activeProfile?.url && (
            <CommandItem
              onSelect={() =>
                runAndClose(() => updateProfileSubscription(activeProfile.id))
              }
            >
              <RefreshCw className="size-4" aria-hidden="true" />
              <span>Update subscription ({activeProfile.name})</span>
            </CommandItem>
          )}

          <CommandItem onSelect={() => runAndClose(() => clearLogs())}>
            <Trash2 className="size-4" aria-hidden="true" />
            <span>Clear logs</span>
          </CommandItem>
        </CommandGroup>

        <CommandSeparator />

        <CommandGroup heading="Navigate">
          {NAV_COMMANDS.map((item) => {
            const Icon = item.icon;
            return (
              <CommandItem
                key={item.id}
                onSelect={() => runAndClose(() => setActiveTab(item.id))}
              >
                <Icon className="size-4" aria-hidden="true" />
                <span>Go to {item.label}</span>
              </CommandItem>
            );
          })}
        </CommandGroup>

        {setups.length > 0 && (
          <>
            <CommandSeparator />
            <CommandGroup heading="Setups">
              {setups.map((s) => {
                const up =
                  s.status === "connected" || s.status === "connecting";
                return (
                  <CommandItem
                    key={s.id}
                    onSelect={() =>
                      runAndClose(() =>
                        up ? disconnectSetup(s.id) : connectSetup(s.id)
                      )
                    }
                  >
                    <Workflow className="size-4" aria-hidden="true" />
                    <span>
                      {up ? "Disconnect" : "Connect"} setup: {s.name}
                    </span>
                    <CommandShortcut>
                      {up ? "Connected" : "Idle"}
                    </CommandShortcut>
                  </CommandItem>
                );
              })}
            </CommandGroup>
          </>
        )}

        {groups.length > 0 && (
          <>
            <CommandSeparator />
            <CommandGroup heading="Groups">
              {groups.map((g) => {
                const chosen = g.servers.find((s) => s.active);
                return (
                  <CommandItem
                    key={g.group.id}
                    onSelect={() =>
                      runAndClose(() => setActiveGroup(g.group.id))
                    }
                  >
                    <Layers className="size-4" aria-hidden="true" />
                    <span>Activate group: {g.group.name}</span>
                    {chosen && (
                      <CommandShortcut>{chosen.name}</CommandShortcut>
                    )}
                  </CommandItem>
                );
              })}
            </CommandGroup>
          </>
        )}

        {activeProfile && nodes.length > 0 && (
          <>
            <CommandSeparator />
            <CommandGroup heading={`Servers (${activeProfile.name})`}>
              {nodes.map((node) => (
                <CommandItem
                  key={node.id}
                  onSelect={() =>
                    runAndClose(() =>
                      selectProxyNode(activeProfile.id, node.id)
                    )
                  }
                >
                  <Server className="size-4" aria-hidden="true" />
                  <span className="truncate">{node.name}</span>
                  {node.latencyMs != null && (
                    <CommandShortcut>{node.latencyMs} ms</CommandShortcut>
                  )}
                </CommandItem>
              ))}
            </CommandGroup>
          </>
        )}
      </CommandList>
    </CommandDialog>
  );
}
