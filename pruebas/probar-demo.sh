#!/usr/bin/env bash
# Prueba de aceptación: la demo debe salir en verde y, con un test roto a propósito, en rojo.
# Uso: pruebas/probar-demo.sh   (CI_WORKDIR cambia dónde se crea la copia temporal)
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
base="${CI_WORKDIR:-${TMPDIR:-/tmp}}"
work="$base/vali-demo-$$"
trap 'find "$work" -delete 2>/dev/null || true' EXIT

cargo build --quiet --release --manifest-path "$root/Cargo.toml"
bin="$root/target/release/vali-pipeline"

# La demo necesita ser un repo propio: el motor prueba un commit
mkdir -p "$work"
cp -r "$root/pruebas/demo-api/." "$work/"
git -C "$work" init -q -b main
git -C "$work" config core.autocrlf false
commit() { git -C "$work" add -A && git -C "$work" -c user.name=demo -c user.email=demo@example.com commit -qm "$1"; }
commit "demo"

echo "== En verde"
"$bin" run --repo "$work"

[ -z "$(git -C "$work" status --porcelain)" ] || { echo "ERROR: la corrida dejó archivos sin ignorar" >&2; exit 1; }
echo "== Con un test roto"
sed "s/validateNote('comprar pan'), null/validateNote('comprar pan'), 'fallo provocado'/" \
  "$work/test/unit.test.js" >"$work/test/unit.test.js.tmp"
mv "$work/test/unit.test.js.tmp" "$work/test/unit.test.js"
commit "fallo provocado"
code=0
"$bin" run --repo "$work" || code=$?
[ "$code" = 1 ] || { echo "ERROR: se esperaba salida 1 y hubo $code" >&2; exit 1; }
history="$("$bin" history --repo "$work" --failed)"
"$bin" logs 2 --repo "$work" --stage calidad | grep -q "fallo provocado" || { echo "ERROR: el historial no guardó la salida" >&2; exit 1; }
printf '%s\n' "$history"
echo "OK: en verde pasa, con el test roto falla y queda en el historial"
