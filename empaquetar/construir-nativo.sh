#!/usr/bin/env bash
# Arma mimic nativo (Rust) para Windows desde Linux: necesita rustup target x86_64-pc-windows-gnu y mingw-w64.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:-$ROOT/salida}"
cd "$ROOT/nativo"
cargo build --release --target x86_64-pc-windows-gnu
STAGE="$(mktemp -d)/mimic"
mkdir -p "$STAGE/plugin-otd"
cp target/x86_64-pc-windows-gnu/release/mimic.exe "$STAGE/"
cp -r "$ROOT/overlay" "$ROOT/datos" "$ROOT/ejemplo" "$ROOT/settings.default.json" "$STAGE/"
cp "$ROOT/plugin-otd/compilado/MimicOTD.dll" "$STAGE/plugin-otd/"
cp "$ROOT/empaquetar/instalar-plugin-otd.bat" "$STAGE/"
printf 'Con este archivo, mimic guarda tus ajustes en esta carpeta.\r\n' > "$STAGE/portable.txt"
mkdir -p "$OUT"
rm -f "$OUT/mimic-nativo-portable.zip"
(cd "$(dirname "$STAGE")" && zip -qr "$OUT/mimic-nativo-portable.zip" mimic)
ls -la "$OUT/mimic-nativo-portable.zip"
