#!/usr/bin/env bash
# Build the current source and install it over the running Lumina: the desktop
# app, the background daemon and the dashboard the daemon serves. The proxy
# service is restarted at the end, so the tunnel comes back with the same
# profile and node.
#
# Usage: bash scripts/update-lumina.sh [--no-app] [--no-service]
#
# Options:
#   --no-app      Do not rebuild or restart the desktop app (daemon only).
#   --no-service  Do not restart the background service.

set -euo pipefail

script_path=${BASH_SOURCE[0]}
repo_root=$(CDPATH='' cd -- "$(dirname -- "$script_path")/.." && pwd -P)
install_dir=${LUMINA_INSTALL_DIR:-$HOME/.local/share/lumina-app}
unit_name=luminad.service
build_app=1
restart_service=1

fail() { printf 'error: %s\n' "$*" >&2; exit 1; }
note() { printf '%s\n' "$*"; }

while [[ $# -gt 0 ]]; do
  case $1 in
    --no-app) build_app=0 ;;
    --no-service) restart_service=0 ;;
    -h|--help)
      sed -n '2,12p' "$script_path"
      exit 0
      ;;
    *) fail "Unknown option: $1" ;;
  esac
  shift
done

[[ -d $install_dir ]] || fail "$install_dir does not exist. Install Lumina first with scripts/install-lumina.sh --build."
[[ -f $install_dir/.lumina-install ]] || fail "$install_dir is not managed by scripts/install-lumina.sh; refusing to overwrite it."

command -v cargo >/dev/null 2>&1 || fail 'Rust/cargo is required to build lumina.'
command -v node >/dev/null 2>&1 || fail 'Node.js is required to build the frontend.'
command -v pnpm >/dev/null 2>&1 || fail 'pnpm is required to build the frontend.'

# 1. The frontend bundle.
if [[ ! -d $repo_root/node_modules ]]; then
  note 'installing frontend dependencies'
  (cd "$repo_root" && pnpm install --frozen-lockfile)
fi
note 'building the frontend bundle'
(cd "$repo_root" && pnpm run build)

# 2. The binaries.
note 'building the background daemon'
(cd "$repo_root" && cargo build --release -p luminad)
if [[ $build_app -eq 1 ]]; then
  note 'building the desktop app'
  (cd "$repo_root" && cargo build --release -p lumina --features tauri/custom-protocol)
fi

# 3. Install over the running build. The binaries are replaced by a rename,
# so a running process keeps its file until it is restarted.
install_binary() {
  local source=$1 target=$2 tmp="$2.new.$$"
  cp -a "$source" "$tmp"
  chmod 755 "$tmp"
  mv -f -- "$tmp" "$target"
}

install_binary "$repo_root/target/release/luminad" "$install_dir/bin/luminad"
if [[ $build_app -eq 1 ]]; then
  install_binary "$repo_root/target/release/lumina" "$install_dir/bin/lumina"
fi

note 'installing the dashboard assets'
web_tmp="$install_dir/web.new.$$"
rm -rf -- "$web_tmp"
mkdir -p "$web_tmp"
if [[ -d $repo_root/dist ]]; then
  cp -a "$repo_root/dist/." "$web_tmp/"
fi
rm -rf -- "$install_dir/web.old.$$"
if [[ -d $install_dir/web ]]; then
  mv -- "$install_dir/web" "$install_dir/web.old.$$"
fi
mv -- "$web_tmp" "$install_dir/web"
rm -rf -- "$install_dir/web.old.$$"

# 4. The desktop app: note whether it is running and how it was started, so
# it comes back the same way.
app_pid=''
app_args=()
if [[ $build_app -eq 1 ]]; then
  # Match the process name, not the path: the path prefix also matches the
  # "luminad" daemon, and killing the wrong one breaks the tunnel.
  app_pid=$(pgrep -u "$(id -u)" -x lumina | head -n 1 || true)
  if [[ -n $app_pid ]]; then
    mapfile -d '' -t app_args < "/proc/$app_pid/cmdline" || app_args=()
    # Drop the binary itself, keep the flags.
    app_args=("${app_args[@]:1}")
  fi
fi

# 5. The background service.
if [[ $restart_service -eq 1 ]] && command -v systemctl >/dev/null 2>&1; then
  if systemctl --user is-active --quiet "$unit_name"; then
    note "restarting $unit_name"
    systemctl --user restart "$unit_name"
  else
    note "warning: $unit_name is not running; start it with: systemctl --user start $unit_name"
  fi
fi

# 6. The desktop app back up with the new build.
if [[ $build_app -eq 1 && -n $app_pid ]]; then
  note 'restarting the desktop app'
  kill "$app_pid" 2>/dev/null || true
  for _ in $(seq 1 20); do
    kill -0 "$app_pid" 2>/dev/null || break
    sleep 0.2
  done
  kill -9 "$app_pid" 2>/dev/null || true
  setsid nohup "$install_dir/bin/lumina" "${app_args[@]}" >/dev/null 2>&1 &
  sleep 1
  if pgrep -u "$(id -u)" -x lumina >/dev/null; then
    note 'desktop app running'
  else
    note 'warning: the desktop app did not come back up; start it with: lumina'
  fi
fi

note 'lumina updated'
