#!/usr/bin/env bash
# Build the app, wrap it in an .app and start it on an iOS simulator — the
# iPhone's counterpart to `build-apk.sh`, for a simulator only: there is no
# signing here that a real phone would accept.
#
#   ios/run-sim.sh                        # the booted simulator
#   DEVICE=<udid> ios/run-sim.sh          # that one, booted if need be
#   SEED=1 ios/run-sim.sh                 # with demo content, in an empty library
#   BUNDLE_ONLY=1 ios/run-sim.sh          # just print the .app's path
#
# Extra arguments go to cargo (e.g. --release).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEVICE="${DEVICE:-booted}"
# A deployment target of our own: cc and the linker otherwise use the SDK's.
export IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-15.0}"

# The simulator runs the Mac's own architecture.
case "$(uname -m)" in
    arm64) TARGET=aarch64-apple-ios-sim ;;
    *) TARGET=x86_64-apple-ios ;;
esac

PROFILE=debug
for arg in "$@"; do
    [[ "$arg" == --release ]] && PROFILE=release
done

cd "$ROOT"
cargo build --bin setlistarray --target "$TARGET" "$@"

OUT="${CARGO_TARGET_DIR:-$ROOT/target}/$TARGET/$PROFILE"
APP="$OUT/SetListArray.app"
mkdir -p "$APP"
cp "$OUT/setlistarray" "$APP/setlistarray"
cp "$ROOT/ios/Info.plist" "$APP/Info.plist"
codesign --force --sign - "$APP"
echo "$APP"

if [[ -n "${BUNDLE_ONLY:-}" ]]; then
    exit 0
fi
if [[ "$DEVICE" != booted ]]; then
    xcrun simctl bootstatus "$DEVICE" -b
fi
xcrun simctl install "$DEVICE" "$APP"
xcrun simctl launch --console-pty "$DEVICE" dev.lostconnection.setlistarray ${SEED:+--seed}
