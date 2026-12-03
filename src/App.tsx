import { Loader2 } from "lucide-react";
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
  const { loading, activeTab, toast } = useLumina();

  if (loading) {
    return (
      <div className="h-screen w-screen flex items-center justify-center bg-[var(--bg-app)] text-[var(--text-secondary)]">
        <div className="flex items-center gap-2.5 text-sm">
          <Loader2 className="w-4 h-4 animate-spin text-[var(--accent)]" />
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
            className={`fixed bottom-5 right-5 z-50 px-4 py-2.5 rounded-xl text-xs font-medium shadow-xl border ${
              toast.kind === "error"
                ? "bg-rose-950/90 border-rose-500/40 text-rose-200"
                : toast.kind === "success"
                  ? "bg-emerald-950/90 border-emerald-500/40 text-emerald-200"
                  : "bg-[var(--bg-surface-elevated)] border-[var(--border-subtle)] text-[var(--text-primary)]"
            }`}
          >
            {toast.message}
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
