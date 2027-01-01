#!/bin/sh
# Blood no sabe incluir archivos: el motor de extensiones se copia como texto
# dentro de blood/src/motor.blood. Con --revisar solo avisa si quedó viejo.
set -e
cd "$(dirname "$0")/.."
out=blood/src/motor.blood
new=$(mktemp)
trap 'rm -f "$new"' EXIT
{
  echo '/// Copia de js/motor.js. No se edita a mano: la genera blood/motor.sh.'
  echo 'namespace txb'
  echo
  printf 'pub const MOTOR: str = r##"'
  cat js/motor.js
  echo '"##'
} > "$new"
if [ "$1" = --revisar ]; then
  cmp -s "$new" "$out" || { echo "Falta correr blood/motor.sh: cambió js/motor.js" >&2; exit 1; }
else
  cp "$new" "$out"
  chmod 644 "$out"
fi
