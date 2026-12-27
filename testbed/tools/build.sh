#!/bin/bash
# build.sh <variant>: arm64 only, for the testbed
set -e
export PATH=$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
R="$(cd "$(dirname "$0")/../.." && pwd)"; O="$HOME/Library/Application Support/BetterGameExperience/testbed/builds/$1"; mkdir -p "$O"
for x in startup_proxy:libwinmm.dylib:libBGE_Chargeur.dylib proxy:libBGD_GameCore_XP2.dylib:BGD_GameCore_XP2.dylib; do IFS=: read c l n <<<"$x"
(cd "$R/$c" && cargo build -j 4 --release --locked --no-default-features --target aarch64-apple-darwin 2>&1 | grep -E "^(warning: unused|error)|Finished|-->" )
rm -f "$O/$n"; cp "$R/$c/target/aarch64-apple-darwin/release/$l" "$O/$n"; install_name_tool -id @rpath/$n "$O/$n" 2>/dev/null; codesign --force --sign - --timestamp=none "$O/$n" 2>/dev/null; done; ls -la "$O"
