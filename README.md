<div align="center">
  <img src="docs/screenshots/home.png" alt="Lumina home screen" width="820" />

  <h1>Lumina</h1>
  <p><strong>A cross-platform desktop proxy client</strong> — a native Tauri UI on top of a headless <code>luminad</code> service that drives sing-box, Xray or PattCore.</p>

  <p>
    <a href="#screenshots">Screenshots</a> ·
    <a href="#features">Features</a> ·
    <a href="#architecture">Architecture</a> ·
    <a href="#building">Build from source</a> ·
    <a href="#license">License</a>
  </p>
</div>

---

Lumina is a desktop VPN/proxy client for Linux, macOS and Windows. It supervises
the traffic core — sing-box, Xray or PattCore — exposes it through a small local
HTTP API (`luminad`), and renders the whole experience in a React + Tailwind
desktop UI built with Tauri.

The split matters: the daemon owns profiles, the core process, routing rules
and system-proxy state, so it can keep running in the background (systemd user
service on Linux) while the window is closed. The UI is a pure client and can
be pointed at a remote `luminad` if you want one control panel for several
machines.


See the [connection continuity guide](docs/connection-continuity.md) for the runtime model, failover measurements, and current limits.

## Screenshots

The Home, Proxies, Connections and mobile examples use sample servers and traffic.

| Home | Proxies |
| --- | --- |
| ![Home](docs/screenshots/home.png) | ![Proxies](docs/screenshots/proxies.png) |

| Groups | Setups |
| --- | --- |
| ![Groups](docs/screenshots/groups.png) | ![Setups](docs/screenshots/setups.png) |

| Routing | Settings |
| --- | --- |
| ![Routing](docs/screenshots/routing.png) | ![Settings](docs/screenshots/settings.png) |

| Profiles | Connection chain |
| --- | --- |
| ![Profiles](docs/screenshots/profiles.png) | ![Chain](docs/screenshots/chain.png) |

| Logs | Mobile layout |
| --- | --- |
| ![Logs](docs/screenshots/logs.png) | ![Mobile](docs/screenshots/mobile-home.png) |

## Install and update

```bash
bash scripts/install-lumina.sh --build   # first install
bash scripts/update-lumina.sh            # update the running client
```

`update-lumina.sh` rebuilds the frontend, the daemon and the desktop app,
installs them over the running build in `~/.local/share/lumina-app`, and
restarts the background service and the desktop app, so the tunnel comes back
with the same profile.

## Features

- **Subscriptions & profiles** — import from a subscription URL or paste raw
  content. Base64 subscription bodies, sing-box JSON outbounds, and plain URI
  lists are all understood; the profile title and traffic counters are read
  from the subscription headers.
- **Protocols** — VLESS (incl. Reality), VMess, Trojan, Shadowsocks,
  Hysteria2, TUIC and WireGuard, with TCP/WS/HTTP/gRPC-style transports and
  TLS options carried through to the generated core config.
- **Three cores** — sing-box, Xray and PattCore. Pick the one you want in
  **Settings → Core engine**, download it on demand, or point Lumina at a
  binary you already have. The daemon writes the matching configuration for
  whichever core is running.
- **Home** shows the default tunnel, its route, proxy mode and local endpoint.
  Select the address to copy it. Use the adjacent controls to edit the listener
  and choose **Apply changes** when ready. Other setups have independent switches.
- **Quick search** opens with Ctrl K or Command K. Search the active profile
  by name, address, protocol, transport or country code. Only the first 60
  matches appear at once. Add a term to narrow the results.
- **Proxies** lets you sort by server name, protocol, speed or latency. Click
  a column again to reverse it, or use the sort menu on a narrow screen.
  Untested servers stay last. Choose **Original order** to reset the list.
  Sorting keeps the same servers in the active pool.
- **Fastest** selects the compatible active server with the lowest measured
  latency across the current filters. If none has a reading, it runs a latency
  test first. Choosing a server or Auto replaces the default setup’s group
  selection. Hysteria2 and TUIC servers require sing-box in Lumina.
- **[Connections](docs/screenshots/connections.png)** lets you inspect and
  close individual connections on sing-box. The Breakdown tab groups traffic
  by host and outbound chain. On Xray and PattCore, the default setup shows
  transfer rates, total traffic and uptime.
- **Latency & speed tests** — per-node ping with TLS diagnostics, a
  Hiddify-style speed-test dialog that measures download and upload throughput,
  and a background "ping all" that keeps running while you browse. The check on
  the Home screen measures the server that really carries the traffic: the
  member the group points at, the server the automatic selection landed on, or
  the node of the profile.
- **Groups** use either a fixed server or automatic recovery. A health check
  must confirm a standby before the supervisor redirects new connections.
  Speed tests run on a separate core. See the [recovery limits](docs/connection-continuity.md#current-limits)
  for how existing connections and different cores behave.
- **Several setups side by side** — every setup is an independent proxy
  endpoint with its own ports, its own subscription or group, its own routing
  rules and its own chain. Run as many as you need; the default setup is the
  one the operating system points at.
- **Routing** — region presets (bypass LAN, Iran, China, Russia, Global) plus
  custom rules matching on domain, domain suffix, domain keyword, IP CIDR or
  port, with proxy / direct / block actions.
- **Proxy modes** — system proxy, proxy-only and TUN.
- **Chaining** — route traffic through an extra hop for extra security or
  unblocking: a Cloudflare WARP account or a second Lumina profile.
- **Live telemetry** streams transfer rates, totals and uptime from the daemon.
  Hover over the Home chart or focus it and press the arrow keys to inspect
  samples from the past minute. The dashboard shows a warning during a stream
  interruption and refreshes its state on recovery.
- **System integration** — minimize to the system tray (the icon says whether
  Lumina is proxying), auto-connect on daemon startup, optional start-on-boot
  via a systemd user unit, and a separate toggle for starting the app itself
  with your desktop session.
- **Single instance** — launching Lumina again brings the running window
  forward instead of opening a second client.
- **Optional password login** — protect the local control API with a
  username/password; sessions use hashed tokens and the endpoint is protected
  against brute-force attempts.
- **Theming** supports system, dark, black and light. Narrow windows use a
  compact header and bottom navigation.

## Architecture

```
┌────────────────────────┐         HTTP + SSE         ┌──────────────────────────┐
│  Lumina UI (Tauri)     │ ─────────────────────────▶ │  luminad (headless)      │
│  React 19 + Tailwind 4 │                            │  axum API on :17420      │
│  src/                  │ ◀───────────────────────── │  crates/lumina-core      │
└────────────────────────┘                            └────────────┬─────────────┘
                                                                  │
                                                        spawns / supervises
                                                                  │
                                                    ┌─────────────▼─────────────┐
                                                    │  traffic core            │
                                                    │  sing-box / Xray /        │
                                                    │  PattCore                │
                                                    └───────────────────────────┘
```

| Crate / directory | Purpose |
| --- | --- |
| `crates/lumina-core` | All the real logic: parsing, config generation, core supervision, routing, auth, storage, system proxy. |
| `crates/luminad` | The daemon binary. Serves the HTTP/SSE API and can also serve the built web UI. |
| `src-tauri` | The Tauri shell (tray icon, service lifecycle commands). |
| `src/` | React frontend (pages, components, store). |

The UI never talks to the core directly. It talks to `luminad` over a single
`POST /api/command` endpoint plus an SSE stream for live events, which means
the same UI works against a daemon on another machine.

### `luminad` CLI

```
luminad serve           Run the service in the foreground (default)
luminad status          Print systemd user service status
luminad start|stop|restart
luminad enable|disable  Toggle start-on-boot
luminad install-unit    Write ~/.config/systemd/user/luminad.service
luminad set-password    Configure login username & password
luminad clear-password  Disable login authentication
luminad version
```

Options for `serve`: `--bind <ip>`, `--port <port>`, `--web-dir <dir>`
(also configurable with `LUMINA_BIND`, `LUMINA_PORT`, `LUMINA_WEB_DIR`).

## Installing

The installer builds everything and puts it in a stable per-user location:
`~/.local/share/lumina-app` for the binaries and dashboard assets, launchers in
`~/.local/bin`, a desktop entry in `~/.local/share/applications`, icons under
`~/.local/share/icons/hicolor`, and a `luminad.service` systemd user unit so
the proxy keeps running in the background.

```bash
bash scripts/install-lumina.sh --build --add-to-path
```

| Option | Effect |
| --- | --- |
| `--build` | Build the frontend bundle and both Rust binaries first. |
| `--add-to-path` | Add the launcher directory to `~/.profile` (only if it is not on `PATH`). |
| `--with-core` | Download the sing-box core once the service is up. |
| `--autostart` | Start the app with the desktop session (it stays in the tray). Can also be toggled later in **Settings → Service & boot**. |
| `--server-only` | Install only the daemon and the browser dashboard. |
| `--no-service` | Do not install or start the systemd user service. |
| `--uninstall` | Remove the app, the daemon, and the systemd user unit. |

### Staying connected across restarts

The daemon keeps the tunnel, not the window: it runs as a systemd user service
with lingering enabled, so it survives a logout and comes back at boot. A
connection that was left open is restored on startup — the same profile, the
same server — and the daemon verifies that the tunnel really carries traffic.
If the remembered server is down, the other servers of the profile are tried
until one answers, and that one is remembered for the next start. A connection
that was closed on purpose stays closed.

Stopping the service keeps the state: the setups that were up come back up
with it, the group the tunnel ran through is still bound to its setup, and the
group still points at the same server. The state is written as it changes, so
a crash loses nothing either.

The interface keeps its own state in the browser storage: the page you were
on, the group that was open, the setup that was being edited and the setup a
page is about are all still there the next time the app starts.

The service and the app start on boot independently: **Settings → Service &
boot** has a toggle for each. "Start service on boot" controls the systemd
unit, "Start app on boot" controls the desktop session entry that brings the
tray icon back.

After installing you get three commands:

```bash
lumina         # launch the desktop app
luminad        # the daemon CLI (serve, status, start, stop, set-password, ...)
luminactl      # shortcut for the service (status, logs, ...)
```

## Building from source

### Prerequisites

- Rust (stable toolchain)
- Node.js 18+ and [pnpm](https://pnpm.io/)
- Tauri's platform prerequisites — on Debian/Ubuntu:
  `libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev
  libssl-dev libayatana-appindicator3-dev librsvg2-dev`

### 1. Build the daemon

```bash
cargo build --release -p luminad
install -m 755 target/release/luminad ~/.local/bin/luminad
```

### 2. Run the desktop app

```bash
pnpm install
pnpm tauri dev      # development
pnpm tauri build    # production bundle (output in src-tauri/target/release/bundle)
```

The desktop app can start, stop and restart `luminad` for you, and can install
a systemd user unit so the daemon comes up automatically.

### 3. Get a core

The core is downloaded on demand from the **Settings → Core engine** panel (or
from the banner on the Home screen). sing-box, Xray and PattCore are all
available: the latest release for your platform is fetched from GitHub and
installed into the app data directory. You can also point Lumina at an existing
binary with a custom core path.

### 4. Web-only mode

`luminad` can serve the compiled frontend itself, so the whole app also works
in a browser:

```bash
pnpm build
luminad serve --port 17420 --web-dir ./dist
```

### Development commands

```bash
pnpm dev         # vite dev server on :1420
pnpm typecheck   # tsc --noEmit
pnpm lint:design
pnpm test:dashboard   # Node 22.18+ with TypeScript stripping
cargo test --workspace --locked
```

## Data & security notes

- Profiles, settings, routing rules and UI state are stored as JSON under the
  platform data directory (`~/.local/share/app.lumina.client` on Linux).
- Passwords are stored as PBKDF2-HMAC-SHA256 hashes with a per-user salt;
  session tokens are stored hashed as well.
- Login is optional and disabled by default — enable it with
  `luminad set-password`.
- Lumina talks to the local daemon over plain HTTP on the loopback interface.
  Do not expose the control port to an untrusted network.

## License

Released under the [MIT License](LICENSE). © 2026 Lumina contributors.

sing-box is a separate project by SagerNet and is licensed under its own terms.
