#!/usr/bin/env bash
# Baut den PDF Splitter fuer Linux und (wenn MinGW installiert ist) fuer Windows.
# Ergebnis landet in dist/:
#   dist/pdf_splitter       Linux
#   dist/pdf_splitter.exe   Windows (eine Datei, keine DLLs noetig)
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
mkdir -p dist

# Rust schreibt sonst den eigenen Home-Pfad in die fertigen Programme.
REMAP=(--config "target.'cfg(all())'.rustflags=['--remap-path-prefix=$HOME=~']")

echo "== Linux"
cargo build --release --locked "${REMAP[@]}"
cp target/release/pdf_splitter dist/

echo "== Windows"
if command -v x86_64-w64-mingw32-gcc >/dev/null; then
    rustup target add x86_64-pc-windows-gnu >/dev/null
    cargo build --release --locked --target x86_64-pc-windows-gnu "${REMAP[@]}"
    cp target/x86_64-pc-windows-gnu/release/pdf_splitter.exe dist/
else
    echo "uebersprungen: MinGW fehlt (sudo pacman -S mingw-w64-gcc)"
fi

ls -lh dist/
