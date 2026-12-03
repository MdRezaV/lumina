import React, { useState } from "react";
import { AlertCircle, Eye, EyeOff, Lock, Server, Shield } from "lucide-react";
import { useLumina } from "../store/useLuminaStore";
import { ToggleSwitch } from "../components/ToggleSwitch";

export function LoginPage() {
  const { authStatus, login, serverUrl, updateServerUrl } = useLumina();
  const [username, setUsername] = useState(authStatus?.username || "admin");
  const [password, setPassword] = useState("");
  const [remember, setRemember] = useState(true);
  const [showPassword, setShowPassword] = useState(false);
  const [showServerConfig, setShowServerConfig] = useState(false);
  const [serverInput, setServerInput] = useState(serverUrl);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    if (!password) {
      setError("Enter your password to continue.");
      return;
    }
    setSubmitting(true);
    try {
      await login(username.trim() || "admin", password, remember);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setSubmitting(false);
    }
  };

  const handleApplyServerUrl = async () => {
    setError(null);
    await updateServerUrl(serverInput);
  };

  return (
    <div className="min-h-[100dvh] w-full flex items-center justify-center bg-[var(--bg-app)] text-[var(--text-primary)] p-4 sm:p-6">
      <div className="surface-card w-full max-w-[420px] rounded-2xl p-6 space-y-5">
        <div className="flex items-center gap-3">
          <div className="w-10 h-10 rounded-xl bg-[var(--bg-raised)] border border-[var(--border-hairline)] flex items-center justify-center text-[var(--positive)]">
            <Shield className="w-5 h-5" strokeWidth={1.5} />
          </div>
          <div>
            <h1 className="text-lg font-semibold leading-tight text-[var(--text-primary)]">
              Lumina Service Login
            </h1>
            <p className="text-xs text-[var(--text-secondary)] mt-0.5">
              Connect to{" "}
              <span className="font-mono text-[var(--text-primary)]">
                {serverUrl}
              </span>
            </p>
          </div>
        </div>

        {error && (
          <div className="flex items-start gap-2.5 rounded-xl border border-[var(--negative)]/40 bg-[var(--negative)]/10 px-3.5 py-2.5 text-xs text-[var(--negative)]">
            <AlertCircle className="w-4 h-4 shrink-0 mt-0.5" strokeWidth={1.5} />
            <span>{error}</span>
          </div>
        )}

        <form onSubmit={handleSubmit} className="space-y-4">
          <div className="space-y-1.5">
            <label className="block text-xs text-[var(--text-secondary)]">
              Username
            </label>
            <input
              type="text"
              autoComplete="username"
              value={username}
              onChange={(e) => setUsername(e.target.value)}
              className="surface-input w-full h-10 rounded-lg px-3.5 text-sm"
            />
          </div>

          <div className="space-y-1.5">
            <label className="block text-xs text-[var(--text-secondary)]">
              Password
            </label>
            <div className="relative">
              <input
                type={showPassword ? "text" : "password"}
                autoComplete="current-password"
                autoFocus
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                placeholder="Enter password"
                className="surface-input w-full h-10 rounded-lg pl-3.5 pr-10 text-sm"
              />
              <button
                type="button"
                onClick={() => setShowPassword((v) => !v)}
                className="absolute right-2.5 top-1/2 -translate-y-1/2 text-[var(--text-muted)] hover:text-[var(--text-primary)] cursor-pointer"
                aria-label={showPassword ? "Hide password" : "Show password"}
              >
                {showPassword ? (
                  <EyeOff className="w-4 h-4" strokeWidth={1.5} />
                ) : (
                  <Eye className="w-4 h-4" strokeWidth={1.5} />
                )}
              </button>
            </div>
          </div>

          <ToggleSwitch
            checked={remember}
            onChange={setRemember}
            label="Remember my session"
            description="Keep me signed in for 30 days on this device"
          />

          <button
            type="submit"
            disabled={submitting}
            className="btn-primary w-full h-10 rounded-lg font-medium text-sm flex items-center justify-center gap-2 disabled:opacity-50 cursor-pointer"
          >
            <Lock className="w-4 h-4" strokeWidth={1.5} />
            <span>{submitting ? "Signing in..." : "Sign in"}</span>
          </button>
        </form>

        <div className="pt-4 border-t border-[var(--border-hairline)]">
          <button
            type="button"
            onClick={() => setShowServerConfig((v) => !v)}
            className="flex items-center gap-2 text-xs text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
          >
            <Server className="w-3.5 h-3.5" strokeWidth={1.5} />
            <span>
              {showServerConfig ? "Hide service URL" : "Change service URL"}
            </span>
          </button>

          {showServerConfig && (
            <div className="mt-3 flex flex-col sm:flex-row gap-2">
              <input
                type="url"
                value={serverInput}
                onChange={(e) => setServerInput(e.target.value)}
                placeholder="http://127.0.0.1:17420"
                className="surface-input flex-1 h-9 rounded-lg px-3 text-xs font-mono"
              />
              <button
                type="button"
                onClick={handleApplyServerUrl}
                className="btn-secondary h-9 px-3 rounded-lg text-xs font-medium cursor-pointer"
              >
                Connect
              </button>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
