#!/usr/bin/env bash
# Build AIDA-X for iOS (`TICKET-011`):
#   1. Materializes single-source Comp 3 `Assets.xcassets`, `.ttf` fonts, and `.svg` vectors
#      from `aidadx_ios` (`export_ios_assets`).
#   2. Builds Rust `libaidadx_ios.a` for iOS Device (`aarch64-apple-ios`) and iOS Simulator
#      (`aarch64-apple-ios-sim`, plus `x86_64-apple-ios` when installed in rustup), and assembles
#      `ios/AidaX/Build/AidaXFFI.xcframework` (`ios-arm64` + simulator slice).
#   3. Generates `ios/AidaX/AidaX.xcodeproj` via `xcodegen` and compiles both `AIDA-X.app`
#      (Standalone) and embedded `AidaXAUv3.appex` (AUv3 Audio Unit) for iOS Device (`arm64`)
#      and iOS Simulator, packaging `dist/AIDA-X-ios-arm64.ipa`.

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IOS_DIR="$REPO_ROOT/ios/AidaX"
BUILD_DIR="$IOS_DIR/Build"
GEN_ASSETS_DIR="$IOS_DIR/Shared/GeneratedAssets"
DIST_DIR="$REPO_ROOT/dist"

cd "$REPO_ROOT"

if [[ "$(uname -s)" != "Darwin" ]]; then
    echo "ERROR: scripts/build-ios.sh requires macOS with Xcode & iOS SDK installed." >&2
    exit 1
fi

echo "==> [1/5] Exporting single-source Comp 3 SwiftUI assets (Assets.xcassets + TTF + SVG)"
cargo run --locked -p aidadx_ios --bin export_ios_assets -- "$GEN_ASSETS_DIR"

echo "==> [2/5] Building Rust libaidadx_ios.a for device & simulator (XCFramework)"
export IPHONEOS_DEPLOYMENT_TARGET="17.0"

INSTALLED_TARGETS="$(rustup target list --installed)"
for req_target in aarch64-apple-ios aarch64-apple-ios-sim; do
    if ! grep -qx "$req_target" <<<"$INSTALLED_TARGETS"; then
        echo "ERROR: Missing Rust target '$req_target'. Install with: rustup target add aarch64-apple-ios aarch64-apple-ios-sim" >&2
        exit 1
    fi
done

RUSTFLAGS="-C target-cpu=apple-a12" cargo build --release --locked -p aidadx_ios --target aarch64-apple-ios
cargo build --release --locked -p aidadx_ios --target aarch64-apple-ios-sim

SIM_LIB="target/aarch64-apple-ios-sim/release/libaidadx_ios.a"
SIM_ARCH_ARGS=(ARCHS=arm64 ONLY_ACTIVE_ARCH=NO)
if grep -qx "x86_64-apple-ios" <<<"$INSTALLED_TARGETS"; then
    echo "==> Building optional x86_64-apple-ios simulator slice"
    cargo build --release --locked -p aidadx_ios --target x86_64-apple-ios
    mkdir -p "$BUILD_DIR/sim-universal"
    lipo -create \
        target/aarch64-apple-ios-sim/release/libaidadx_ios.a \
        target/x86_64-apple-ios/release/libaidadx_ios.a \
        -output "$BUILD_DIR/sim-universal/libaidadx_ios.a"
    SIM_LIB="$BUILD_DIR/sim-universal/libaidadx_ios.a"
    SIM_ARCH_ARGS=()
fi

rm -rf "$BUILD_DIR/AidaXFFI.xcframework"
xcodebuild -create-xcframework \
    -library target/aarch64-apple-ios/release/libaidadx_ios.a \
    -headers crates/aidadx_ios/include \
    -library "$SIM_LIB" \
    -headers crates/aidadx_ios/include \
    -output "$BUILD_DIR/AidaXFFI.xcframework"

echo "==> [3/5] Generating Xcode project via XcodeGen"
if ! command -v xcodegen >/dev/null 2>&1; then
    echo "ERROR: xcodegen not found on PATH. Install with: brew install xcodegen" >&2
    exit 1
fi
xcodegen generate --spec "$IOS_DIR/project.yml" --project "$IOS_DIR"

echo "==> [4/5] Compiling AidaXApp (.app) + AidaXAUv3 (.appex) for iOS Device (arm64)"
xcodebuild \
    -project "$IOS_DIR/AidaX.xcodeproj" \
    -scheme AidaXApp \
    -configuration Release \
    -destination "generic/platform=iOS" \
    -derivedDataPath "$BUILD_DIR/DerivedDataDevice" \
    CODE_SIGNING_ALLOWED=NO \
    CODE_SIGNING_REQUIRED=NO \
    CODE_SIGN_IDENTITY="" \
    build

DEVICE_APP="$BUILD_DIR/DerivedDataDevice/Build/Products/Release-iphoneos/AidaXApp.app"
if [[ ! -d "$DEVICE_APP" && -d "$BUILD_DIR/DerivedDataDevice/Build/Products/Release-iphoneos/AIDA-X.app" ]]; then
    DEVICE_APP="$BUILD_DIR/DerivedDataDevice/Build/Products/Release-iphoneos/AIDA-X.app"
fi
DEVICE_APPEX="$DEVICE_APP/PlugIns/AidaXAUv3.appex"
[[ -d "$DEVICE_APP" ]] || { echo "ERROR: Missing $DEVICE_APP" >&2; exit 1; }
[[ -d "$DEVICE_APPEX" ]] || { echo "ERROR: Missing embedded AUv3 $DEVICE_APPEX" >&2; exit 1; }

echo "==> [5/5] Compiling AidaXApp + AidaXAUv3 for iOS Simulator & packaging unsigned .ipa"
xcodebuild \
    -project "$IOS_DIR/AidaX.xcodeproj" \
    -scheme AidaXApp \
    -configuration Release \
    -destination "generic/platform=iOS Simulator" \
    -derivedDataPath "$BUILD_DIR/DerivedDataSim" \
    ${SIM_ARCH_ARGS[@]+"${SIM_ARCH_ARGS[@]}"} \
    CODE_SIGNING_ALLOWED=NO \
    CODE_SIGNING_REQUIRED=NO \
    CODE_SIGN_IDENTITY="" \
    build

mkdir -p "$DIST_DIR" "$BUILD_DIR/ipa_stage/Payload"
rm -rf "$BUILD_DIR/ipa_stage/Payload/AIDA-X.app"
cp -R "$DEVICE_APP" "$BUILD_DIR/ipa_stage/Payload/AIDA-X.app"
(
    cd "$BUILD_DIR/ipa_stage"
    zip -r -q -y "$DIST_DIR/AIDA-X-ios-arm64.ipa" Payload
)
(
    cd "$DIST_DIR"
    shasum -a 256 "AIDA-X-ios-arm64.ipa" > "AIDA-X-ios-arm64.ipa.sha256"
    cat "AIDA-X-ios-arm64.ipa.sha256"
)
ls -lh "$DIST_DIR/AIDA-X-ios-arm64.ipa" "$DEVICE_APPEX"
echo "==> iOS AUv3 (.appex) + Standalone (.ipa) build succeeded!"
