#!/usr/bin/env bash
# Paridad con GitLab: el `.gitlab-ci.yml` generado debe dar lo mismo que el motor local.
# Lo ejecuta gitlab-ci-local en un contenedor con el Docker de la máquina; no es un GitLab real.
# Los stages con Docker usan Docker-en-Docker, que necesita modo privilegiado (también en un runner real).
# Uso: pruebas/probar-gitlab.sh   (CI_WORKDIR cambia dónde se crea la copia temporal)
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
base="${CI_WORKDIR:-${TMPDIR:-/tmp}}"
work="$base/vali-gitlab-$$"
tool=vali-gitlab-ci-local:4.77.1
trap 'find "$work" -delete 2>/dev/null || true' EXIT

cargo build --quiet --release --manifest-path "$root/Cargo.toml"
bin="$root/target/release/vali-pipeline"

docker build -q -t "$tool" - >/dev/null <<'EOF'
FROM docker:29-cli AS docker
FROM node:24-bookworm
RUN apt-get update && apt-get install -y --no-install-recommends rsync && rm -rf /var/lib/apt/lists/*
COPY --from=docker /usr/local/bin/docker /usr/local/bin/docker
RUN npm install -g gitlab-ci-local@4.77.1
EOF

commit() { git -C "$1" add -A && git -C "$1" -c user.name=demo -c user.email=demo@example.com commit -qm "$2"; }
repo() {
  git -C "$1" init -q -b main
  git -C "$1" config core.autocrlf false
  commit "$1" "demo"
  "$bin" generate --repo "$1" --provider gitlab
  commit "$1" "pipeline de GitLab"
  "$bin" generate --repo "$1" --check
}
# gitlab() <carpeta>
gitlab() {
  local mount
  mount="$(cd "$1" && { pwd -W 2>/dev/null || pwd; })"
  MSYS_NO_PATHCONV=1 docker run --rm -v /var/run/docker.sock:/var/run/docker.sock -v "$mount:/repo" -w /repo "$tool" \
    sh -c 'git config --global --add safe.directory /repo && gitlab-ci-local --privileged'
}
# same() <carpeta> <ok|fail>: el motor local y GitLab deben terminar igual
same() {
  local local_result=ok gitlab_result=ok
  "$bin" run --repo "$1" || local_result=fail
  gitlab "$1" || gitlab_result=fail
  [ "$local_result $gitlab_result" = "$2 $2" ] ||
    { echo "ERROR: se esperaba $2 y hubo local=$local_result, gitlab=$gitlab_result" >&2; exit 1; }
}

mkdir -p "$work/demo" "$work/bordes/.vali-pipeline" "$work/roto/.vali-pipeline"
cp -r "$root/pruebas/demo-api/." "$work/demo/"
repo "$work/demo"

# Informa sin detener y aun así entrega el artefacto; imagen que no es root; nombre de variable con punto
cat >"$work/bordes/.vali-pipeline/spec.json" <<'EOF'
{ "schemaVersion": 1, "name": "bordes",
  "triggers": [{ "event": "pullRequest", "branches": ["main"] }, { "event": "push", "branches": ["main"] }],
  "stages": [
    { "name": "informa", "mode": "report", "image": "nginxinc/nginx-unprivileged:1.29-alpine",
      "produces": [{ "name": "salida", "path": "salida" }],
      "steps": [
        { "run": "touch /usr/local/vali && mkdir salida && echo hecho > salida/dato" },
        { "run": "exit 1" },
        { "run": "rm -rf salida" }
      ] },
    { "name": "consume", "dependsOn": ["informa"], "image": "alpine:3.22", "consumes": ["salida"],
      "steps": [
        { "run": "test \"$(cat salida/dato)\" = hecho && test ! -e .vali-artifacts" },
        { "run": "test \"$(printenv a.b)\" = \"it's \\$HOME\"", "env": { "a.b": { "value": "it's $HOME" } } }
      ] }
  ] }
EOF
repo "$work/bordes"

# `report` perdona hallazgos, no un paso que no puede empezar
cat >"$work/roto/.vali-pipeline/spec.json" <<'EOF'
{ "schemaVersion": 1, "name": "roto",
  "triggers": [{ "event": "pullRequest", "branches": ["main"] }, { "event": "push", "branches": ["main"] }],
  "stages": [
    { "name": "informa", "mode": "report", "image": "alpine:3.22",
      "steps": [{ "run": "true", "workingDirectory": "no-existe" }] }
  ] }
EOF
repo "$work/roto"

echo "== La demo, en verde"
same "$work/demo" ok

echo "== Con un test roto"
sed "s/validateNote('comprar pan'), null/validateNote('comprar pan'), 'fallo provocado'/" \
  "$work/demo/test/unit.test.js" >"$work/demo/test/unit.test.js.tmp"
mv "$work/demo/test/unit.test.js.tmp" "$work/demo/test/unit.test.js"
commit "$work/demo" "fallo provocado"
same "$work/demo" fail

echo "== Casos límite"
same "$work/bordes" ok
same "$work/roto" fail
echo "OK: el motor local y GitLab coinciden en los cuatro casos"
