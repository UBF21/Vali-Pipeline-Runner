#!/usr/bin/env bash
# Prueba de aceptación de `init`: un repo de Node y otro de .NET deben correr sin editar el spec.
# Uso: pruebas/probar-init.sh   (CI_WORKDIR cambia dónde se crean las copias temporales)
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
base="${CI_WORKDIR:-${TMPDIR:-/tmp}}"
work="$base/vali-init-$$"
trap 'find "$work" -delete 2>/dev/null || true' EXIT

cargo build --quiet --release --manifest-path "$root/Cargo.toml"
bin="$root/target/release/vali-pipeline"

for demo in demo-api demo-dotnet; do
  dir="$work/$demo"
  mkdir -p "$dir"
  cp -r "$root/pruebas/$demo/." "$dir/"
  find "$dir/.vali-pipeline" -delete 2>/dev/null || true
  git -C "$dir" init -q -b main
  git -C "$dir" config core.autocrlf false
  git -C "$dir" add -A
  git -C "$dir" -c user.name=demo -c user.email=demo@example.com commit -qm "$demo"
  echo "== $demo"
  "$bin" init --yes --repo "$dir"
  "$bin" run --repo "$dir"
done
echo "OK: ambos corren con el spec generado"
