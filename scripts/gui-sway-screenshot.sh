#!/bin/sh
# SPDX-FileCopyrightText: 2026 Paul Bunch
# SPDX-License-Identifier: Apache-2.0

set -eu

CALL_PWD=$(pwd)
SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
REPO_ROOT=$(CDPATH= cd -- "$SCRIPT_DIR/.." && pwd)

BIN="$REPO_ROOT/target/debug/vvv"
DEFAULT_CSV="$REPO_ROOT/crates/vvv-app/tests/fixtures/series.csv"

CSV_PATH="$DEFAULT_CSV"
SWAY_CONF=""
SCREEN_SIZE="1920x1080"
RES_SET=0
USING_BUILTIN=0
CMD=""
KEY_NAME=""
KEY_REPEAT=1
COMBO=""
OUT_PATH="$CALL_PWD/vvv-shot.png"
SEND_RETURN=0
# App startup and render wait. 0.2s was too short in headless tests; 0.5s
# covers startup and a 300k-point CSV. -w overrides it for slower cases.
WAIT_SEC="0.5"
WTYPE_SETTLE_SEC="0.3"
WTYPE_SETTLE_MS=""

# sway binds a virtual keyboard's keymap asynchronously. Without this pause the
# first keycode is sent before the client has a wl_keyboard, so `:` is lost.
wt_text() {
  wtype -s "$WTYPE_SETTLE_MS" -d 20 -- "$1"
}

wt_key() {
  wtype -s "$WTYPE_SETTLE_MS" -k "$1"
}

# Quote a path for the vvv command parser: double quotes with backslash
# escapes for `\` and `"`.
quote_arg() {
  printf '"%s"' "$(printf '%s' "$1" | sed 's/[\\"]/\\&/g')"
}

usage() {
  cat <<'EOF'
Usage: gui-sway-screenshot.sh [-f csv] [-s sway_conf] [-R WxH] [-x cmd] [-k key] [-K count] [-m combo] [-o out.png] [-w sec] [-t ms] [-r] [-h]

Options:
  -f PATH   Input CSV file (default: crates/vvv-app/tests/fixtures/series.csv)
  -s PATH   Sway config file (default: built-in headless config)
  -R WxH    Headless output resolution for the built-in config (default: 1920x1080)
  -x CMD    Text/command sent via wtype (include leading ':' when testing ':' commands)
  -k KEY    Special key sent via wtype -k after -x/-r (e.g. Tab, Escape, Down, Up)
  -K COUNT  Repeat the -k key COUNT times (default: 1)
  -m COMBO  Key combo sent after -x/-r (e.g. Ctrl+n, Ctrl+p, Ctrl++, Shift+Tab)
  -o PATH   Output PNG path or directory (default: <cwd>/vvv-shot.png)
  -w SEC    Wait time in seconds after startup/actions (default: 0.5)
  -t SEC    Settle after creating the wtype virtual keyboard (default: 0.3)
  -r        Send Return key after -x CMD
  -h        Show this help

Notes:
  - Runs the prebuilt target/debug/vvv binary; rebuild with cargo build after code changes.
  - Uses a built-in 1920x1080 sway config unless -s is provided.
  - Requires sway, wtype, and grim available in PATH.
EOF
}

normalize_mod() {
  case "$1" in
    Ctrl|CTRL|ctrl|Control|control) printf '%s\n' "ctrl" ;;
    Shift|SHIFT|shift) printf '%s\n' "shift" ;;
    Alt|ALT|alt) printf '%s\n' "alt" ;;
    Super|SUPER|super|Meta|meta|Logo|logo) printf '%s\n' "logo" ;;
    *) printf '%s\n' "$1" ;;
  esac
}

send_combo() {
  raw="$1"

  if [ -z "$raw" ]; then
    echo "error: empty key combo" >&2
    exit 1
  fi

  case "$raw" in
    *++)
      # Ends with '++': trailing '+' is the key itself (e.g., "Ctrl++", "Ctrl+Shift++")
      key="+"
      mods_str="${raw%++}"
      ;;
    *+*)
      # The last token after '+' is the key; preceding tokens are modifiers
      key="${raw##*+}"
      mods_str="${raw%+*}"
      ;;
    *)
      # Single key without modifiers (including lone "+")
      key="$raw"
      mods_str=""
      ;;
  esac

  if [ -z "$key" ]; then
    echo "error: missing key in combo '$raw'" >&2
    exit 1
  fi

  # Normalize literal '+' to XKB key name expected by wtype
  [ "$key" = "+" ] && key="plus"

  set -- -s "$WTYPE_SETTLE_MS"
  applied_mods=""
  if [ -n "$mods_str" ]; then
    rest="$mods_str"
    while :; do
      case "$rest" in
        *+*)
          m="${rest%%+*}"
          rest="${rest#*+}"
          ;;
        *)
          m="$rest"
          rest=""
          ;;
      esac

      if [ -z "$m" ]; then
        echo "error: empty modifier in combo '$raw'" >&2
        exit 1
      fi

      nm=$(normalize_mod "$m")
      set -- "$@" -M "$nm"
      if [ -n "$applied_mods" ]; then
        applied_mods="$applied_mods $nm"
      else
        applied_mods="$nm"
      fi

      [ -z "$rest" ] && break
    done
  fi

  set -- "$@" -k "$key"
  for m in $applied_mods; do
    set -- "$@" -m "$m"
  done
  wtype "$@"
}

while getopts "f:s:R:x:k:K:m:o:w:t:rh" opt; do
  case "$opt" in
    f) CSV_PATH="$OPTARG" ;;
    s) SWAY_CONF="$OPTARG" ;;
    R) SCREEN_SIZE="$OPTARG"; RES_SET=1 ;;
    x) CMD="$OPTARG" ;;
    k) KEY_NAME="$OPTARG" ;;
    K) KEY_REPEAT="$OPTARG" ;;
    m) COMBO="$OPTARG" ;;
    o) OUT_PATH="$OPTARG" ;;
    w) WAIT_SEC="$OPTARG" ;;
    t) WTYPE_SETTLE_SEC="$OPTARG" ;;
    r) SEND_RETURN=1 ;;
    h)
      usage
      exit 0
      ;;
    *)
      usage >&2
      exit 1
      ;;
  esac
done
shift $((OPTIND - 1))

if [ "$#" -gt 0 ]; then
  echo "error: unexpected positional arguments: $*" >&2
  usage >&2
  exit 1
fi

case "$KEY_REPEAT" in
  ''|*[!0-9]*|0)
    echo "error: invalid -K '$KEY_REPEAT' (positive integer)" >&2
    exit 1
    ;;
esac

case "$WTYPE_SETTLE_SEC" in
  ''|*[!0-9.]*|.*|*.|*.*.*)
    echo "error: invalid -t '$WTYPE_SETTLE_SEC' (seconds, e.g. 0.3)" >&2
    exit 1
    ;;
esac
WTYPE_SETTLE_MS=$(awk -v s="$WTYPE_SETTLE_SEC" 'BEGIN { ms = s * 1000; if (ms < 1) exit 1; printf "%d", ms }') || {
  echo "error: invalid -t '$WTYPE_SETTLE_SEC' (must be greater than 0)" >&2
  exit 1
}

case "$CSV_PATH" in
  /*) ;;
  *) CSV_PATH="$CALL_PWD/$CSV_PATH" ;;
esac

if [ -n "$SWAY_CONF" ]; then
  case "$SWAY_CONF" in
    /*) ;;
    *) SWAY_CONF="$CALL_PWD/$SWAY_CONF" ;;
  esac
fi

case "$OUT_PATH" in
  /*) ;;
  *) OUT_PATH="$CALL_PWD/$OUT_PATH" ;;
esac

if [ -d "$OUT_PATH" ]; then
  OUT_PATH="${OUT_PATH%/}/vvv-shot.png"
fi

if [ ! -x "$BIN" ]; then
  echo "error: binary not found at $BIN (run cargo build first)" >&2
  exit 1
fi

if [ -n "$SWAY_CONF" ] && [ ! -f "$SWAY_CONF" ]; then
  echo "error: sway config not found at $SWAY_CONF" >&2
  exit 1
fi

if [ "$RES_SET" -eq 1 ] && [ -n "$SWAY_CONF" ]; then
  echo "error: -R only applies to the built-in sway config; do not combine it with -s" >&2
  exit 1
fi

INVALID_RES=0
case "$SCREEN_SIZE" in
  *[!0-9x]*|x*|*x|*x*x*) INVALID_RES=1 ;;
  *x*) ;;
  *) INVALID_RES=1 ;;
esac
if [ "$INVALID_RES" -eq 1 ]; then
  echo "error: invalid resolution '$SCREEN_SIZE' (expected WIDTHxHEIGHT, e.g. 1920x1080)" >&2
  exit 1
fi

for cmd_name in awk sed sway wtype grim; do
  if ! command -v "$cmd_name" >/dev/null 2>&1; then
    echo "error: required tool '$cmd_name' not found in PATH" >&2
    exit 1
  fi
done

OUT_DIR=$(dirname -- "$OUT_PATH")
mkdir -p "$OUT_DIR"

RUN_DIR=$(mktemp -d "${TMPDIR:-/tmp}/vvv-gui-test.XXXXXX")
chmod 700 "$RUN_DIR"

if [ -z "$SWAY_CONF" ]; then
  USING_BUILTIN=1
  SWAY_CONF="$RUN_DIR/sway.conf"
  cat >"$SWAY_CONF" <<EOF
output * resolution $SCREEN_SIZE
output * bg #202020 solid_color
default_border none
default_floating_border none
for_window [app_id=".*"] fullscreen enable
for_window [class=".*"] fullscreen enable
EOF
fi

if [ "$USING_BUILTIN" -eq 1 ]; then
  echo "gui-sway-screenshot: starting headless sway $SCREEN_SIZE; waiting for vvv..."
else
  echo "gui-sway-screenshot: starting headless sway (custom config); waiting for vvv..."
fi

SWAY_PID=""
APP_PID=""
SUCCEEDED=0

cleanup() {
  set +e
  if [ -n "$APP_PID" ] && kill -0 "$APP_PID" 2>/dev/null; then
    kill "$APP_PID" 2>/dev/null || true
    wait "$APP_PID" 2>/dev/null || true
  fi
  if [ -n "$SWAY_PID" ] && kill -0 "$SWAY_PID" 2>/dev/null; then
    kill "$SWAY_PID" 2>/dev/null || true
    wait "$SWAY_PID" 2>/dev/null || true
  fi

  if [ "$SUCCEEDED" -eq 0 ] && [ -d "$RUN_DIR" ]; then
    FAIL_LOG_DIR="$OUT_DIR/.vvv-gui-fail-$$"
    mkdir -p "$FAIL_LOG_DIR" 2>/dev/null || true
    [ -f "$RUN_DIR/sway.log" ] && cp "$RUN_DIR/sway.log" "$FAIL_LOG_DIR/" 2>/dev/null || true
    [ -f "$RUN_DIR/vvv.log" ] && cp "$RUN_DIR/vvv.log" "$FAIL_LOG_DIR/" 2>/dev/null || true
    echo "debug logs saved to $FAIL_LOG_DIR" >&2
  fi

  rm -rf "$RUN_DIR"
}

trap cleanup EXIT INT TERM

export XDG_RUNTIME_DIR="$RUN_DIR"
export WLR_BACKENDS=headless
export WLR_LIBINPUT_NO_DEVICES=1
export WLR_RENDERER=pixman
export LIBGL_ALWAYS_SOFTWARE=1

sway -c "$SWAY_CONF" >"$RUN_DIR/sway.log" 2>&1 &
SWAY_PID=$!

SOCK=""
i=0
while [ "$i" -lt 50 ]; do
  SOCK=$(find "$RUN_DIR" -maxdepth 1 -name 'wayland-*' ! -name '*.lock' 2>/dev/null | head -n 1 || true)
  if [ -n "$SOCK" ]; then
    break
  fi
  i=$((i + 1))
  sleep 0.1
done

if [ -z "$SOCK" ]; then
  echo "error: wayland socket did not appear; see $RUN_DIR/sway.log" >&2
  exit 1
fi

export WAYLAND_DISPLAY
WAYLAND_DISPLAY=$(basename -- "$SOCK")

"$BIN" >"$RUN_DIR/vvv.log" 2>&1 &
APP_PID=$!
sleep "$WAIT_SEC"

if ! kill -0 "$APP_PID" 2>/dev/null; then
  echo "error: vvv exited early; see $RUN_DIR/vvv.log" >&2
  exit 1
fi

if [ -f "$CSV_PATH" ]; then
  open_path=$(quote_arg "$CSV_PATH")
  wt_text ":open $open_path"
  wt_key Return
  sleep "$WAIT_SEC"
else
  echo "warning: csv fixture not found at $CSV_PATH, skipping :open" >&2
fi

DID_INPUT=0

if [ -n "$CMD" ]; then
  wt_text "$CMD"
  DID_INPUT=1
  if [ "$SEND_RETURN" -eq 1 ]; then
    wt_key Return
  fi
elif [ "$SEND_RETURN" -eq 1 ]; then
  wt_key Return
  DID_INPUT=1
fi

if [ -n "$COMBO" ]; then
  send_combo "$COMBO"
  DID_INPUT=1
fi

if [ -n "$KEY_NAME" ]; then
  i=0
  while [ "$i" -lt "$KEY_REPEAT" ]; do
    wt_key "$KEY_NAME"
    i=$((i + 1))
  done
  DID_INPUT=1
fi

if [ "$DID_INPUT" -eq 1 ]; then
  sleep "$WAIT_SEC"
fi

TMP_SHOT="$OUT_DIR/.vvv-shot-$$.png"
grim "$TMP_SHOT"
mv -f "$TMP_SHOT" "$OUT_PATH"
SUCCEEDED=1

echo "screenshot saved to $OUT_PATH"
