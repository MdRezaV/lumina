import { useState } from "react";
import { Loader2, Play, RotateCw, ServerCrash, X } from "lucide-react";
import { AddProfileModal } from "./components/AddProfileModal";
import { MobileBottomNav, MobileHeader, Sidebar } from "./components/Sidebar";
import { localService } from "./lib/tauri";
import { ChainPage } from "./pages/ChainPage";
import { GroupsPage } from "./pages/GroupsPage";
import { HomePage } from "./pages/HomePage";
import { LoginPage } from "./pages/LoginPage";
import { LogsPage } from "./pages/LogsPage";
import { ProfilesPage } from "./pages/ProfilesPage";
import { ProxiesPage } from "./pages/ProxiesPage";
import { RoutingPage } from "./pages/RoutingPage";
import { SettingsPage } from "./pages/SettingsPage";
import { LuminaProvider, useLumina } from "./store/useLuminaStore";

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
    <div className="min-h-[100dvh] w-full flex items-center justify-center bg-[var(--bg-app)] text-[var(--text-primary)] p-4 sm:p-6">
      <div className="surface-card w-full max-w-[440px] rounded-2xl p-6 space-y-5">
        <div className="flex items-center gap-3">
          <div className="w-10 h-10 rounded-xl bg-[var(--bg-raised)] border border-[var(--border-hairline)] flex items-center justify-center text-[var(--negative)]">
            <ServerCrash className="w-5 h-5" strokeWidth={1.5} />
          </div>
          <div>
            <h1 className="text-lg font-semibold text-[var(--text-primary)]">
              Lumina Service Unreachable
            </h1>
            <p className="text-xs text-[var(--text-secondary)] mt-0.5">
              Cannot reach <span className="font-mono">{serverUrl}</span>
            </p>
          </div>
        </div>

        <p className="text-xs text-[var(--text-secondary)] leading-relaxed">
          The UI connects only to the <span className="font-mono">luminad</span>{" "}
          background service. Start the local service or point the UI to a
          remote <span className="font-mono">luminad</span> instance.
        </p>

        <div className="flex flex-wrap gap-2">
          {localService.isAvailable() && (
            <button
              type="button"
              disabled={starting}
              onClick={handleStartLocal}
              className="btn-primary h-10 flex-1 rounded-lg px-4 text-sm font-medium flex items-center justify-center gap-2 disabled:opacity-50 cursor-pointer"
            >
              {starting ? (
                <Loader2 className="w-4 h-4 animate-spin" strokeWidth={1.5} />
              ) : (
                <Play className="w-4 h-4" strokeWidth={1.5} />
              )}
              <span>{starting ? "Starting..." : "Start local service"}</span>
            </button>
          )}
          <button
            type="button"
            onClick={checkConnectionAndAuth}
            className="btn-secondary h-10 rounded-lg px-4 text-sm font-medium flex items-center justify-center gap-2 cursor-pointer"
          >
            <RotateCw className="w-4 h-4" strokeWidth={1.5} />
            <span>Retry</span>
          </button>
        </div>

        <div className="pt-4 border-t border-[var(--border-hairline)] space-y-2">
          <label
            htmlFor="offline-service-url"
            className="block text-xs text-[var(--text-secondary)]"
          >
            Service URL
          </label>
          <div className="flex gap-2">
            <input
              id="offline-service-url"
              type="url"
              value={urlInput}
              onChange={(e) => setUrlInput(e.target.value)}
              placeholder="http://127.0.0.1:17420"
              className="surface-input flex-1 h-9 rounded-lg px-3 text-xs font-mono"
            />
            <button
              type="button"
              onClick={() => updateServerUrl(urlInput)}
              className="btn-secondary h-9 px-3 rounded-lg text-xs font-medium cursor-pointer"
            >
              Connect
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

function LuminaShell() {
  const {
    loading,
    serviceReachable,
    authStatus,
    activeTab,
    toast,
    dismissToast,
  } = useLumina();

  if (loading) {
    return (
      <div className="h-[100dvh] w-full flex items-center justify-center bg-[var(--bg-app)] text-[var(--text-secondary)]">
        <div className="flex items-center gap-2.5 text-sm">
          <Loader2
            className="w-4 h-4 animate-spin text-[var(--text-primary)]"
            strokeWidth={1.5}
            aria-hidden="true"
          />
          <span>Connecting to Lumina service</span>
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
    <div className="h-[100dvh] w-full flex flex-col md:flex-row overflow-hidden bg-[var(--bg-app)] text-[var(--text-primary)]">
      <MobileHeader />
      <Sidebar />

      <main className="flex-1 min-w-0 min-h-0 overflow-hidden relative">
        {activeTab === "home" && <HomePage />}
        {activeTab === "proxies" && <ProxiesPage />}
        {activeTab === "groups" && <GroupsPage />}
        {activeTab === "profiles" && <ProfilesPage />}
        {activeTab === "chain" && <ChainPage />}
        {activeTab === "routing" && <RoutingPage />}
        {activeTab === "logs" && <LogsPage />}
        {activeTab === "settings" && <SettingsPage />}

        {toast && (
          <div
            role="status"
            aria-live="polite"
            className="fixed bottom-16 md:bottom-5 left-3 right-3 md:left-auto md:right-5 z-50 surface-raised flex items-center justify-between md:justify-start gap-2.5 pl-3.5 pr-2.5 py-2 rounded-xl text-xs font-medium text-[var(--text-primary)]"
          >
            <span
              className={`w-1.5 h-1.5 rounded-full shrink-0 ${
                toast.kind === "error"
                  ? "bg-[var(--negative)]"
                  : toast.kind === "success"
                    ? "bg-[var(--positive)]"
                    : "bg-[var(--text-secondary)]"
              }`}
              aria-hidden="true"
            />
            <span>{toast.message}</span>
            <button
              type="button"
              aria-label="Dismiss notification"
              onClick={dismissToast}
              className="p-1 rounded-md text-[var(--text-muted)] interactive-hover hover:text-[var(--text-primary)] cursor-pointer"
            >
              <X className="w-3.5 h-3.5" strokeWidth={1.5} aria-hidden="true" />
            </button>
          </div>
        )}
      </main>

      <MobileBottomNav />
      <AddProfileModal />
    </div>
  );
}

export function App() {
  return (
    <LuminaProvider>
      <LuminaShell />
    </LuminaProvider>
  );
}

export default App;
