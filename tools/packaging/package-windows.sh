#!/usr/bin/env bash
# Cross-build the 64-bit Windows game on Linux (Rust windows-gnu target + MinGW) and make
# the three Windows downloads in tools/packaging/dist/:
#   Axe-n-Stax-<ver>-Windows-x64-Setup.exe  per-user installer (Start menu, uninstaller)
#   Axe-n-Stax-<ver>-Windows-x64.zip        no-install: the exe on its own
# Needs MinGW-w64 and NSIS (makensis) on PATH; defaults to ~/.local/opt/{mingw,nsis}/bin.
# Unsigned: Windows SmartScreen warns until the build is code-signed.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
PKG="$ROOT/tools/packaging"
export PATH="$HOME/.local/opt/mingw/bin:$HOME/.local/opt/nsis/bin:$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/build}"
version=$(grep -m1 '^version' "$ROOT/game/engine/Cargo.toml" | cut -d'"' -f2)
stage=$(mktemp -d -p "$CARGO_TARGET_DIR" win-stage.XXXXXX)
trap 'rm -rf -- "$stage"' EXIT
cp "$PKG/icons/icon.ico" "$stage/icon.ico"
cat > "$stage/game.rc" <<RC
1 ICON "$stage/icon.ico"
1 VERSIONINFO
FILEVERSION ${version//./,},0
PRODUCTVERSION ${version//./,},0
FILEOS 0x40004
FILETYPE 1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "ProductName", "Axe'n'Stax"
   VALUE "FileDescription", "Axe'n'Stax"
   VALUE "FileVersion", "$version"
   VALUE "ProductVersion", "$version"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x409, 1200
 END
END
RC
x86_64-w64-mingw32-windres --preprocessor=x86_64-w64-mingw32-gcc --preprocessor-arg=-E \
    --preprocessor-arg=-xc -i "$stage/game.rc" -O coff -o "$stage/game.o"
(cd "$ROOT/game/engine" && cargo rustc --locked --release -j "${CARGO_BUILD_JOBS:-3}" \
    --target x86_64-pc-windows-gnu --bin axenstax-engine -- -C "link-arg=$stage/game.o")
x86_64-w64-mingw32-strip -s -o "$stage/axenstax.exe" \
    "$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release/axenstax-engine.exe"
docs="$stage/docs"; mkdir -p "$docs"
install -m644 "$ROOT/LICENSE" "$docs/LICENSE.txt"
[ -f "$PKG/THIRD-PARTY-NOTICES.txt" ] && install -m644 "$PKG/THIRD-PARTY-NOTICES.txt" "$docs/THIRD-PARTY-NOTICES.txt"
out="$PKG/dist"; mkdir -p "$out"
makensis -V2 -DVERSION="$version" -DGAME="$stage/axenstax.exe" -DICON="$stage/icon.ico" \
    -DDOCS="$docs" -DOUT="$out/Axe-n-Stax-$version-Windows-x64-Setup.exe" "$PKG/windows/installer.nsi"
rm -f "$out/Axe-n-Stax-$version-Windows-x64.zip"
cp "$stage/axenstax.exe" "$stage/Axe-n-Stax.exe"
(cd "$stage" && zip -q -9 "$out/Axe-n-Stax-$version-Windows-x64.zip" Axe-n-Stax.exe docs/*)
ls -la "$out"
