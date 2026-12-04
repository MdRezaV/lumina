import React, { useState } from "react"
import { AlertCircle, Eye, EyeOff, Lock, Server } from "lucide-react"
import { LuminaMark } from "../components/LuminaMark"
import { Button } from "../components/ui/button"
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "../components/ui/card"
import { Field, FieldGroup, FieldLabel } from "../components/ui/field"
import { Input } from "../components/ui/input"
import { Label } from "../components/ui/label"
import {
  InputGroup,
  InputGroupAddon,
  InputGroupButton,
  InputGroupInput,
} from "../components/ui/input-group"
import { Switch } from "../components/ui/switch"
import { useLumina } from "../store/useLuminaStore"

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
    <div className="grid min-h-[100dvh] w-full place-items-center bg-canvas px-4 py-10">
      <div className="w-full max-w-[420px]">
        <div className="mb-7 flex flex-col items-center gap-3 text-center">
          <LuminaMark className="text-foreground" withWordmark />
          <p className="text-[13px] leading-relaxed text-muted-foreground">
            Sign in to the service at{" "}
            <span className="font-mono text-foreground">{serverUrl}</span>
          </p>
        </div>

        <Card className="gap-0 py-0 shadow-sm">
          <CardHeader className="border-b border-hairline">
            <CardTitle>Sign in</CardTitle>
            <CardDescription>
              This instance protects its API with a password.
            </CardDescription>
          </CardHeader>

          <CardContent>
            <form onSubmit={handleSubmit} className="flex flex-col gap-5">
              {error && (
                <div
                  role="alert"
                  className="flex items-start gap-2 rounded-lg border border-destructive/30 bg-destructive/10 px-3 py-2.5 text-[13px] text-destructive"
                >
                  <AlertCircle
                    className="mt-0.5 size-4 shrink-0"
                    strokeWidth={1.6}
                    aria-hidden="true"
                  />
                  <span>{error}</span>
                </div>
              )}

              <FieldGroup>
                <Field>
                  <FieldLabel htmlFor="login-username">Username</FieldLabel>
                  <Input
                    id="login-username"
                    type="text"
                    autoComplete="username"
                    value={username}
                    onChange={(e) => setUsername(e.target.value)}
                  />
                </Field>

                <Field>
                  <FieldLabel htmlFor="login-password">Password</FieldLabel>
                  <InputGroup className="h-9">
                    <InputGroupInput
                      id="login-password"
                      type={showPassword ? "text" : "password"}
                      autoComplete="current-password"
                      autoFocus
                      value={password}
                      onChange={(e) => setPassword(e.target.value)}
                      placeholder="Enter password"
                    />
                    <InputGroupAddon align="inline-end">
                      <InputGroupButton
                        size="icon-xs"
                        variant="ghost"
                        aria-label={
                          showPassword ? "Hide password" : "Show password"
                        }
                        onClick={() => setShowPassword((v) => !v)}
                        className="text-muted-foreground hover:text-foreground"
                      >
                        {showPassword ? (
                          <EyeOff aria-hidden="true" />
                        ) : (
                          <Eye aria-hidden="true" />
                        )}
                      </InputGroupButton>
                    </InputGroupAddon>
                  </InputGroup>
                </Field>

                <div className="flex items-center justify-between gap-3">
                  <Label htmlFor="login-remember" className="text-[13px]">
                    Remember this device
                  </Label>
                  <Switch
                    id="login-remember"
                    checked={remember}
                    onCheckedChange={setRemember}
                  />
                </div>
              </FieldGroup>

              <Button type="submit" disabled={submitting} className="w-full">
                <Lock data-icon="inline-start" />
                {submitting ? "Signing in" : "Sign in"}
              </Button>
            </form>

            <div className="mt-5 border-t border-hairline pt-4">
              <button
                type="button"
                onClick={() => setShowServerConfig((v) => !v)}
                aria-expanded={showServerConfig}
                className="inline-flex items-center gap-2 text-[13px] text-muted-foreground transition-colors hover:text-foreground"
              >
                <Server className="size-3.5" strokeWidth={1.6} aria-hidden="true" />
                {showServerConfig ? "Hide service address" : "Change service address"}
              </button>

              {showServerConfig && (
                <div className="mt-3 flex flex-col gap-2 sm:flex-row">
                  <Input
                    type="url"
                    value={serverInput}
                    onChange={(e) => setServerInput(e.target.value)}
                    placeholder="http://127.0.0.1:17420"
                    aria-label="Service address"
                    className="font-mono text-xs"
                  />
                  <Button
                    type="button"
                    variant="outline"
                    onClick={handleApplyServerUrl}
                  >
                    Connect
                  </Button>
                </div>
              )}
            </div>
          </CardContent>
        </Card>
      </div>
    </div>
  );
}
