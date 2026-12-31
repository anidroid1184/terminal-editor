#!/bin/sh
# Instala tx en Linux, macOS o Android (Termux).
#   curl -fsSL https://raw.githubusercontent.com/anidroid1184/terminal-editor/main/instalar.sh | sh
set -eu

repo=anidroid1184/terminal-editor
base="${TX_DESCARGAS:-https://raw.githubusercontent.com/$repo/descargas}"
falla() { echo "No se pudo instalar: $*" >&2; exit 1; }

# Todo va en una función para que una descarga cortada no ejecute medio script.
principal() {
  case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) t=x86_64-unknown-linux-musl ;;
    Linux-aarch64 | Linux-arm64) t=aarch64-unknown-linux-musl ;;
    Darwin-arm64) t=aarch64-apple-darwin ;;
    Darwin-x86_64) t=x86_64-apple-darwin ;;
    *) falla "no hay versión para $(uname -s) $(uname -m)" ;;
  esac
  if [ -n "${TERMUX_VERSION:-}" ]; then dir="$PREFIX/bin"; else dir="${TX_DIR:-$HOME/.local/bin}"; fi
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT

  echo "Descargando tx…"
  curl -fsSL "$base/SHA256SUMS" -o "$tmp/sumas" || falla "GitHub no respondió con los archivos; revisa tu conexión e intenta de nuevo"
  curl -fL --progress-bar "$base/tx-$t" -o "$tmp/tx" || falla "la descarga se cortó"
  quiero=$(awk -v f="tx-$t" '$2 == f { print $1 }' "$tmp/sumas")
  if command -v sha256sum >/dev/null; then tengo=$(sha256sum "$tmp/tx"); else tengo=$(shasum -a 256 "$tmp/tx"); fi
  [ -n "$quiero" ] && [ "$quiero" = "${tengo%% *}" ] || falla "la descarga llegó dañada; intenta de nuevo"

  chmod +x "$tmp/tx"
  "$tmp/tx" --version >/dev/null || falla "el programa no arranca en este sistema"
  mkdir -p "$dir"
  # Se copia al lado y se renombra: así se puede actualizar con tx abierto.
  cp "$tmp/tx" "$dir/.tx.nuevo"
  mv -f "$dir/.tx.nuevo" "$dir/tx"
  echo "Listo: $("$dir/tx" --version) quedó en $dir/tx"

  case ":$PATH:" in
    *":$dir:"*) echo "Escribe tx dentro de la carpeta de un proyecto para empezar." ;;
    *)
      case "${SHELL:-}" in
        */zsh) rc="$HOME/.zshrc" ;;
        */fish) rc="" ;;
        *) rc="$HOME/.bashrc" ;;
      esac
      if [ -n "$rc" ]; then
        linea="export PATH=\"$dir:\$PATH\""
        grep -qsF "$linea" "$rc" || printf '\n# tx\n%s\n' "$linea" >> "$rc"
        echo "Agregué $dir a tu PATH en $rc. Abre una terminal nueva y escribe tx."
      else
        echo "Agrega $dir a tu PATH y escribe tx."
      fi ;;
  esac
}
principal
