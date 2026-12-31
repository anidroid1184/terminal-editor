#!/bin/sh
# Instala tx en Linux, macOS o Android (Termux).
set -eu
repo=anidroid1184/terminal-editor
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) t=x86_64-unknown-linux-musl ;;
  Linux-aarch64 | Linux-arm64) t=aarch64-unknown-linux-musl ;;
  Darwin-arm64) t=aarch64-apple-darwin ;;
  Darwin-x86_64) t=x86_64-apple-darwin ;;
  *) echo "No hay un binario para $(uname -s) $(uname -m). Compílalo con: cargo install --git https://github.com/$repo"; exit 1 ;;
esac
if [ -n "${TERMUX_VERSION:-}" ]; then dir="$PREFIX/bin"; else dir="$HOME/.local/bin"; fi
mkdir -p "$dir"
curl -fL --progress-bar "https://github.com/$repo/releases/latest/download/tx-$t" -o "$dir/tx.nuevo"
chmod +x "$dir/tx.nuevo"
mv "$dir/tx.nuevo" "$dir/tx"
echo "Listo: $("$dir/tx" --version) en $dir/tx"
case ":$PATH:" in *":$dir:"*) ;; *) echo "Agrega $dir a tu PATH para abrirlo escribiendo tx" ;; esac
