import { lazy, Suspense, useEffect, useState } from "react"
import { Loader2, Play, RotateCw, ServerCrash } from "lucide-react"
import { toast as sonnerToast } from "sonner"
import { AddProfileModal } from "./components/AddProfileModal"
import { AppShell } from "./components/AppShell"
import { CommandPalette } from "./components/CommandPalette"
import { LuminaMark } from "./components/LuminaMark"
import { Button } from "./components/ui/button"
import { Card, CardContent } from "./components/ui/card"
import { Input } from "./components/ui/input"
import { Label } from "./components/ui/label"
import { Toaster } from "./components/ui/sonner"
import { useWebsiteMonitor } from "./hooks/useWebsiteMonitor"
import { localService } from "./lib/tauri"
import { HomePage } from "./pages/HomePage"
import { LoginPage } from "./pages/LoginPage"
import { LuminaProvider, useLumina } from "./store/useLuminaStore"

const CanvasPage = lazy(() =>
  import("./pages/CanvasPage").then((m) => ({ default: m.CanvasPage }))
)
const ConnectionsPage = lazy(() =>
  import("./pages/ConnectionsPage").then((m) => ({ default: m.ConnectionsPage }))
)
const LogsPage = lazy(() =>
  import("./pages/LogsPage").then((m) => ({ default: m.LogsPage }))
)
const MonitoringPage = lazy(() =>
  import("./pages/MonitoringPage").then((m) => ({ default: m.MonitoringPage }))
)
const ProfilesPage = lazy(() =>
  import("./pages/ProfilesPage").then((m) => ({ default: m.ProfilesPage }))
)
const ProxiesPage = lazy(() =>
  import("./pages/ProxiesPage").then((m) => ({ default: m.ProxiesPage }))
)
const RoutingPage = lazy(() =>
  import("./pages/RoutingPage").then((m) => ({ default: m.RoutingPage }))
)
const SettingsPage = lazy(() =>
  import("./pages/SettingsPage").then((m) => ({ default: m.SettingsPage }))
)

function ServiceOfflineScreen() {
  const {
    serverUrl,
    updateServerUrl,
    checkConnectionAndAuth,
    startLocalService,
  } = useLumina();
  const [urlInput, setUrlInput] = useState(serverUrl);
  const [starting, setStarting] = useState(false);

  const handleStartLocal = async () => {
    setStarting(true);
    try {
      await startLocalService();
    } finally {
      setStarting(false);
    }
  };

  return (
    <div className="grid min-h-[100dvh] w-full place-items-center bg-canvas p-4 sm:p-6">
      <Card className="w-full max-w-[460px] gap-0 py-0 shadow-sm">
        <CardContent className="flex flex-col gap-5 p-6">
          <div className="flex items-start gap-3">
            <span className="grid size-10 shrink-0 place-items-center rounded-xl border border-danger/30 bg-danger-soft text-danger">
              <ServerCrash className="size-5" strokeWidth={1.5} aria-hidden="true" />
            </span>
            <div className="min-w-0">
              <h1 className="font-heading text-lg font-semibold tracking-tight">
                Service unreachable
              </h1>
              <p className="mt-1 font-mono text-xs text-muted-foreground break-all">
                {serverUrl}
              </p>
            </div>
          </div>

          <p className="text-[13px] leading-relaxed text-muted-foreground">
            The interface talks to the <span className="font-mono">luminad</span>{" "}
            background service. Start it locally, or point the interface at a
            remote <span className="font-mono">luminad</span> instance.
          </p>

          <div className="flex flex-wrap gap-2">
            {localService.isAvailable() && (
              <Button
                type="button"
                disabled={starting}
                onClick={handleStartLocal}
                className="flex-1"
              >
                {starting ? (
                  <Loader2 className="animate-spin" data-icon="inline-start" />
                ) : (
                  <Play data-icon="inline-start" />
                )}
                {starting ? "Starting" : "Start local service"}
              </Button>
            )}
            <Button type="button" variant="outline" onClick={checkConnectionAndAuth}>
              <RotateCw data-icon="inline-start" />
              Retry
            </Button>
          </div>

          <div className="flex flex-col gap-2 border-t border-hairline pt-4">
            <Label htmlFor="offline-service-url">Service URL</Label>
            <div className="flex gap-2">
              <Input
                id="offline-service-url"
                type="url"
                value={urlInput}
                onChange={(e) => setUrlInput(e.target.value)}
                placeholder="http://127.0.0.1:17420"
                className="font-mono text-xs"
              />
              <Button
                type="button"
                variant="outline"
                onClick={() => updateServerUrl(urlInput)}
              >
                Connect
              </Button>
            </div>
          </div>
        </CardContent>
      </Card>
    </div>
  );
}

function ToastBridge() {
  const { toast, dismissToast } = useLumina();

  useEffect(() => {
    if (!toast) return;
    const options = {
      duration: 3800,
      closeButton: true,
      onDismiss: () => dismissToast(),
    };
    const id =
      toast.kind === "error"
        ? sonnerToast.error(toast.message, options)
        : toast.kind === "success"
          ? sonnerToast.success(toast.message, options)
          : sonnerToast.info(toast.message, options);
    return () => {
      sonnerToast.dismiss(id);
    };
  }, [toast, dismissToast]);

  return null;
}

function LuminaShell() {
  const { loading, serviceReachable, authStatus, activeTab, setups, serverUrl, settings } = useLumina();
  const monitor = useWebsiteMonitor(
    setups, serverUrl, !loading && serviceReachable && (!authStatus?.authRequired || authStatus.authenticated),
  );

  if (loading) {
    return (
      <div className="grid h-[100dvh] w-full place-items-center bg-canvas">
        <div className="flex flex-col items-center gap-4">
          <LuminaMark className="animate-pulse text-foreground" withWordmark />
          <div className="flex items-center gap-2 text-[13px] text-muted-foreground">
            <Loader2
              className="size-3.5 animate-spin"
              strokeWidth={1.5}
              aria-hidden="true"
            />
            <span>Connecting to the Lumina service</span>
          </div>
        </div>
      </div>
    );
  }

  if (!serviceReachable) {
    return <ServiceOfflineScreen />;
  }

  if (authStatus?.authRequired && !authStatus.authenticated) {
    return <LoginPage />;
  }

  return (
    <AppShell>
      <Suspense
        fallback={
          <div className="grid h-full min-h-[240px] w-full place-items-center text-muted-foreground">
            <Loader2 className="size-4 animate-spin" aria-hidden="true" />
          </div>
        }
      >
        {activeTab === "home" && <HomePage />}
        {activeTab === "proxies" && <ProxiesPage />}
        {activeTab === "setups" && <CanvasPage />}
        {activeTab === "profiles" && <ProfilesPage />}
        {activeTab === "connections" && <ConnectionsPage />}
        {activeTab === "monitoring" && <MonitoringPage monitor={monitor} setups={setups} theme={settings.theme} />}
        {activeTab === "routing" && <RoutingPage />}
        {activeTab === "logs" && <LogsPage />}
        {activeTab === "settings" && <SettingsPage />}
      </Suspense>

      <AddProfileModal />
      <CommandPalette />
    </AppShell>
  );
}

export function App() {
  return (
    <LuminaProvider>
      <LuminaShell />
      <ToastBridge />
      <Toaster />
    </LuminaProvider>
  );
}

export default App;
