import { AlertCircle, CheckCircle2, Info, Loader2, X } from "lucide-react";
import { AddProfileModal } from "./components/AddProfileModal";
import { Sidebar } from "./components/Sidebar";
import { HomePage } from "./pages/HomePage";
import { LogsPage } from "./pages/LogsPage";
import { ProfilesPage } from "./pages/ProfilesPage";
import { ProxiesPage } from "./pages/ProxiesPage";
import { RoutingPage } from "./pages/RoutingPage";
import { SettingsPage } from "./pages/SettingsPage";
import { LuminaProvider, useLumina } from "./store/useLuminaStore";

function LuminaShell() {
  const { loading, activeTab, toast, dismissToast } = useLumina();

  if (loading) {
    return (
      <div className="h-screen w-screen flex items-center justify-center bg-[var(--bg-app)] text-[var(--text-secondary)]">
        <div className="flex items-center gap-2.5 text-sm">
          <Loader2 className="w-4 h-4 animate-spin text-[var(--accent)]" aria-hidden="true" />
          <span>Starting Lumina...</span>
        </div>
      </div>
    );
  }

  return (
    <div className="h-screen w-screen flex overflow-hidden bg-[var(--bg-app)] text-[var(--text-primary)]">
      <Sidebar />

      <main className="flex-1 h-full overflow-hidden relative">
        {activeTab === "home" && <HomePage />}
        {activeTab === "proxies" && <ProxiesPage />}
        {activeTab === "profiles" && <ProfilesPage />}
        {activeTab === "routing" && <RoutingPage />}
        {activeTab === "logs" && <LogsPage />}
        {activeTab === "settings" && <SettingsPage />}

        {toast && (
          <div
            role="status"
            aria-live="polite"
            className={`fixed bottom-5 right-5 z-50 flex items-center gap-2.5 pl-3.5 pr-2.5 py-2.5 rounded-xl text-xs font-medium shadow-xl border ${
              toast.kind === "error"
                ? "bg-rose-950/95 border-rose-500/40 text-rose-100"
                : toast.kind === "success"
                  ? "bg-emerald-950/95 border-emerald-500/40 text-emerald-100"
                  : "surface-elevated text-[var(--text-primary)]"
            }`}
          >
            {toast.kind === "error" ? (
              <AlertCircle className="w-4 h-4 text-rose-400 shrink-0" aria-hidden="true" />
            ) : toast.kind === "success" ? (
              <CheckCircle2 className="w-4 h-4 text-emerald-400 shrink-0" aria-hidden="true" />
            ) : (
              <Info className="w-4 h-4 text-[var(--accent)] shrink-0" aria-hidden="true" />
            )}
            <span>{toast.message}</span>
            <button
              type="button"
              aria-label="Dismiss notification"
              onClick={dismissToast}
              className="p-1 rounded-lg opacity-70 hover:opacity-100 cursor-pointer"
            >
              <X className="w-3.5 h-3.5" aria-hidden="true" />
            </button>
          </div>
        )}
      </main>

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
