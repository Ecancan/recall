#!/bin/sh
# Recall installer (macOS / Linux, x86_64 / arm64). No Python, no root needed.
#
#   curl -fsSL https://github.com/Ecancan/recall/releases/latest/download/install.sh | sh
#   # wire every agent harness to a central Recall MCP server in one go:
#   curl -fsSL .../install.sh | sh -s -- --remote https://host:8443/mcp --token-file ~/.config/recall/mcp.token
#   # or wire them to a local store:
#   curl -fsSL .../install.sh | sh -s -- --local
#   # upgrade later with: recall upgrade
#
# Env: RECALL_VERSION (tag, default latest), RECALL_INSTALL_DIR (default ~/.local/bin),
#      RECALL_REPO (default Ecancan/recall), RECALL_BASE_URL (mirror with the release assets).
set -eu

REPO=${RECALL_REPO:-Ecancan/recall}
VERSION=${RECALL_VERSION:-latest}
DIR=${RECALL_INSTALL_DIR:-$HOME/.local/bin}
WIRE=""; REMOTE=""; TOKEN_FILE=""; FROM_SOURCE=0

while [ $# -gt 0 ]; do
  case "$1" in
    --remote) REMOTE=$2; WIRE=remote; shift 2 ;;
    --token-file) TOKEN_FILE=$2; shift 2 ;;
    --local) WIRE=local; shift ;;
    --dir) DIR=$2; shift 2 ;;
    --version) VERSION=$2; shift 2 ;;
    --from-source) FROM_SOURCE=1; shift ;;
    -h|--help) sed -n '2,13p' "$0" 2>/dev/null || true; exit 0 ;;
    *) echo "recall-install: unknown option $1" >&2; exit 2 ;;
  esac
done

say() { printf 'recall-install: %s\n' "$*"; }
die() { printf 'recall-install: error: %s\n' "$*" >&2; exit 1; }
have() { command -v "$1" >/dev/null 2>&1; }

fetch() { # url out
  if have curl; then curl -fsSL --retry 3 -o "$2" "$1"
  elif have wget; then wget -q -O "$2" "$1"
  else die "need curl or wget"; fi
}

target() {
  os=$(uname -s); arch=$(uname -m)
  case "$arch" in x86_64|amd64) arch=x86_64 ;; arm64|aarch64) arch=aarch64 ;; *) die "unsupported CPU $arch" ;; esac
  case "$os" in
    Darwin) echo "$arch-apple-darwin" ;;
    Linux) echo "$arch-unknown-linux-musl" ;;
    *) die "unsupported OS $os (Windows: use install.ps1)" ;;
  esac
}

install_release() {
  t=$(target); asset="recall-$t.tar.gz"
  if [ -n "${RECALL_BASE_URL:-}" ]; then base=$RECALL_BASE_URL
  elif [ "$VERSION" = latest ]; then base="https://github.com/$REPO/releases/latest/download"
  else base="https://github.com/$REPO/releases/download/$VERSION"; fi
  tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
  say "downloading $asset ($VERSION)"
  fetch "$base/$asset" "$tmp/$asset" || return 1
  fetch "$base/SHA256SUMS" "$tmp/SHA256SUMS" || die "SHA256SUMS missing in release; refusing unverified binary"
  want=$(grep " $asset\$" "$tmp/SHA256SUMS" | awk '{print $1}')
  [ -n "$want" ] || die "$asset not listed in SHA256SUMS"
  if have sha256sum; then got=$(sha256sum "$tmp/$asset" | awk '{print $1}')
  else got=$(shasum -a 256 "$tmp/$asset" | awk '{print $1}'); fi
  [ "$want" = "$got" ] || die "checksum mismatch for $asset"
  tar -xzf "$tmp/$asset" -C "$tmp"
  mkdir -p "$DIR"
  install -m 0755 "$tmp/recall-$t/recall" "$DIR/recall.new" 2>/dev/null || { cp "$tmp/recall-$t/recall" "$DIR/recall.new"; chmod 0755 "$DIR/recall.new"; }
  mv -f "$DIR/recall.new" "$DIR/recall"
  # macOS: binaries fetched with curl carry no quarantine flag, but clear it if present
  if [ "$(uname -s)" = Darwin ] && have xattr; then xattr -d com.apple.quarantine "$DIR/recall" 2>/dev/null || true; fi
}

install_source() {
  have cargo || die "no prebuilt release found and cargo is not installed (https://rustup.rs)"
  say "building from source with cargo (web UI not embedded; use 'recall serve --dist')"
  root=$(mktemp -d)
  cargo install --locked --git "https://github.com/$REPO" --root "$root" recall
  mkdir -p "$DIR"; mv -f "$root/bin/recall" "$DIR/recall"; rm -rf "$root"
}

if [ "$FROM_SOURCE" = 1 ]; then install_source
else install_release || { say "prebuilt download failed, falling back to source build"; install_source; }
fi

BIN="$DIR/recall"
[ -x "$BIN" ] || die "install failed: $BIN missing"
say "installed $("$BIN" --version) -> $BIN"
case ":$PATH:" in *":$DIR:"*) ;; *) say "add to PATH: export PATH=\"$DIR:\$PATH\"" ;; esac

# Convert a legacy Python install (configs, hooks, units, PATH entry points) and
# upgrade the store; safe to run on every install/upgrade (idempotent, keeps backups).
"$BIN" migrate --apply || say "migrate reported problems (see above); nothing was lost, backups are in ~/.recall/backups"

case "$WIRE" in
  remote)
    set -- install all --remote "$REMOTE"
    [ -n "$TOKEN_FILE" ] && set -- "$@" --token-file "$TOKEN_FILE"
    "$BIN" "$@" ;;
  local) "$BIN" install all ;;
  *) say "next: '$BIN install all' (local store) or '$BIN install all --remote <url> --token-file <file>' (central server)" ;;
esac
