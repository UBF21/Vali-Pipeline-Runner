#!/usr/bin/env bash
# Los scripts de despliegue, rollback y migración de Azure contra un Resource Manager FALSO.
# Comprueba la lógica; no que Azure acepte las peticiones: eso necesita una suscripción.
# Uso: pruebas/probar-azure.sh
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
base="${CI_WORKDIR:-${TMPDIR:-/tmp}}"
work="$base/vali-azure-$$"
trap 'find "$work" -delete 2>/dev/null || true' EXIT
mkdir -p "$work"
native="$(cd "$work" && { pwd -W 2>/dev/null || pwd; })"

VALI_DUMP="$native" cargo test --quiet --manifest-path "$root/Cargo.toml" -p vali-core --test azure -- --ignored dump_scripts

docker build -q -t vali-azure-falso - >/dev/null <<'EOF'
FROM node:24-bookworm
RUN apt-get update && apt-get install -y --no-install-recommends jq && rm -rf /var/lib/apt/lists/*
EOF

mount="$(cd "$root/pruebas/azure" && { pwd -W 2>/dev/null || pwd; })"
MSYS_NO_PATHCONV=1 docker run --rm --network none -v "$native:/scripts:ro" -v "$mount:/prueba:ro" \
  vali-azure-falso sh /prueba/escenarios.sh
