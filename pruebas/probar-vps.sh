#!/usr/bin/env bash
# Aceptación de la etapa 0.5 en un servidor SIN salida a internet: la imagen viaja por SSH,
# se despliega, se vuelve atrás y una versión que no arranca no deja el servicio caído.
# El servidor es un contenedor local con SSH y Docker; no toca ninguna nube.
# Uso: CI_WORKDIR=C:/ruta bash pruebas/probar-vps.sh
set -euo pipefail

work="${CI_WORKDIR:?indica en CI_WORKDIR dónde crear los clones}/vali-demo-vps"
root="$(cd "$(dirname "$0")/.." && (pwd -W 2>/dev/null || pwd))"
server=vali-demo-vps
ssh_port=12222
web_port=18080
export MSYS_NO_PATHCONV=1 # las rutas del servidor empiezan por `/`

fail() {
  echo "FALLA: $1" >&2
  exit 1
}
on_server() { docker exec "$server" sh -c "$1"; }

cargo build -q --manifest-path "$root/Cargo.toml"
pipeline() { "$root/target/debug/vali-pipeline" --repo "$work/repo" "$@"; }

[ ! -e "$work" ] || fail "ya existe $work: bórralo antes de repetir la prueba"
mkdir -p "$work"
ssh-keygen -q -t ed25519 -N '' -f "$work/llave"

echo "== servidor"
docker build -q -t vali-demo-vps "$root/pruebas/vps" >/dev/null
docker rm -f "$server" >/dev/null 2>&1 || true
trap 'docker rm -f -v "$server" >/dev/null 2>&1 || true' EXIT
docker run -d --privileged --name "$server" -e DOCKER_TLS_CERTDIR= \
  -p "$ssh_port:22" -p "$web_port:8080" vali-demo-vps >/dev/null
tries=0
until docker exec "$server" docker info >/dev/null 2>&1; do
  tries=$((tries + 1))
  [ "$tries" -lt 60 ] || fail "el Docker del servidor no arrancó"
  sleep 1
done
docker exec -i "$server" sh -c 'mkdir -p /root/.ssh && cat >/root/.ssh/authorized_keys && chmod 600 /root/.ssh/authorized_keys' <"$work/llave.pub"
on_server /usr/sbin/sshd
fingerprint=$(on_server "ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub" | cut -d ' ' -f 2)
# Sin salida: ni el servidor ni sus contenedores abren conexiones hacia fuera
on_server "iptables -I OUTPUT -o eth0 -m conntrack --ctstate NEW -j DROP
  iptables -I DOCKER-USER -o eth0 -m conntrack --ctstate NEW -j DROP"
! on_server "timeout 20 docker pull -q hello-world" >/dev/null 2>&1 || fail "el servidor todavía descarga de internet"

git init -q --bare "$work/origin.git"
cp -r "$root/pruebas/demo-api" "$work/repo"
mkdir -p "$work/repo/.vali-pipeline"
printf '.vali-pipeline/history.db\n.vali-pipeline/secrets.*\nnode_modules/\n' >"$work/repo/.gitignore"
printf 'SMOKE_TOKEN=valor-que-no-debe-verse\n' >"$work/repo/.vali-pipeline/secrets.dev.local.env"

cat >"$work/repo/docker-compose.yml" <<'EOF'
services:
  api:
    image: api:${IMAGE_TAG}
    ports: ["8080:3000"]
    restart: unless-stopped
    healthcheck:
      test: ["CMD", "node", "-e", "fetch('http://localhost:3000/health').then(r=>process.exit(r.ok?0:1),()=>process.exit(1))"]
      interval: 3s
      retries: 5
EOF

cat >"$work/repo/.vali-pipeline/spec.json" <<EOF
{
  "schemaVersion": 1,
  "name": "vali-demo-api",
  "tools": { "node": "24" },
  "triggers": [{ "event": "push", "branches": ["main"] }],
  "images": [{ "name": "api", "platform": "linux/amd64" }],
  "secrets": [{ "name": "SMOKE_TOKEN", "source": { "kind": "native" } }],
  "environments": [{
    "name": "dev", "branch": "main", "deployEnabled": true,
    "variables": { "SMOKE_URL": "http://host.docker.internal:$web_port/health" },
    "identity": { "kind": "ssh", "host": "host.docker.internal", "port": $ssh_port, "user": "root",
                  "keyPathVariable": "VALI_DEMO_KEY", "hostKeyFingerprint": "$fingerprint" },
    "registry": { "kind": "ssh-transfer", "keepVersions": 2 },
    "target": { "kind": "ssh-compose", "remotePath": "/opt/vali-demo", "composeFile": "docker-compose.yml",
                "service": "api" }
  }],
  "stages": [
    { "name": "calidad", "steps": [{ "action": "InstallDependencies" }, { "run": "npm test" }] },
    { "name": "publicar", "access": "deploy", "docker": true, "dependsOn": ["calidad"], "steps": [
      { "action": "BuildImage", "params": { "image": "api" } },
      { "action": "ScanImage", "params": { "image": "api" } },
      { "action": "PublishImage", "params": { "image": "api" } }
    ] },
    { "name": "desplegar", "access": "deploy", "dependsOn": ["publicar"], "steps": [
      { "action": "RunMigrations", "params": { "image": "api", "command": "echo migrado" } },
      { "action": "DeployApp", "params": { "image": "api" } },
      { "action": "SmokeTest", "env": { "URL": { "var": "SMOKE_URL" } } },
      { "name": "Secreto", "run": "echo token=\$SMOKE_TOKEN", "env": { "SMOKE_TOKEN": { "secret": "SMOKE_TOKEN" } } }
    ] }
  ]
}
EOF

export VALI_DEMO_KEY="$work/llave"
git -C "$work/repo" init -q -b main
git -C "$work/repo" config core.autocrlf false
git -C "$work/repo" remote add origin "$work/origin.git"
commit() {
  git -C "$work/repo" add -A
  git -C "$work/repo" commit -qm "$1"
  git -C "$work/repo" push -q origin main
}
tag() { echo "sha-$(git -C "$work/repo" rev-parse HEAD | cut -c 1-7)"; }
running() { on_server "docker ps --format '{{.Image}}'"; }
deploy() { pipeline deploy --environment=dev --force-local --verbose 2>&1 | tee "$work/deploy.log"; }
rollback() { pipeline rollback --environment=dev --force-local --verbose 2>&1 | tee "$work/rollback.log"; }
new_version() { echo "// $1" >>"$work/repo/src/server.js"; }
spec="$work/repo/.vali-pipeline/spec.json"

echo "== 1. primera versión, con migración, secreto y prueba de humo"
commit "version 1"
deploy || fail "el primer despliegue"
first=$(tag)
[ "$(running)" = "api:$first" ] || fail "corre $(running)"
grep -q "token=\*\*\*" "$work/deploy.log" || fail "el secreto no llegó o no se ocultó"
! grep -qF valor-que-no-debe-verse "$work/deploy.log" || fail "el secreto salió en claro"

echo "== 2. segunda versión y vuelta a la primera"
new_version "version 2"
commit "version 2"
deploy || fail "el segundo despliegue"
second=$(tag)
[ "$(running)" = "api:$second" ] || fail "corre $(running)"
rollback || fail "el rollback"
[ "$(running)" = "api:$first" ] || fail "el rollback dejó $(running)"

echo "== 3. una migración que falla no despliega"
deploy || fail "volver a la segunda"
new_version "version 3"
sed -i 's/"command": "echo migrado"/"command": "exit 3"/' "$spec"
commit "version 3"
! deploy || fail "desplegó con la migración fallida"
grep -q "la migración terminó con 3" "$work/deploy.log" || fail "falló por otra cosa"
[ "$(running)" = "api:$second" ] || fail "la migración fallida cambió lo que corre"

echo "== 4. una versión que no arranca vuelve sola a la anterior"
sed -i 's/"command": "exit 3"/"command": "echo migrado"/' "$spec"
sed -i 's|    restart: unless-stopped|    command: ["node", "no-existe.js"]\n&|' "$work/repo/docker-compose.yml"
commit "version 4"
! deploy || fail "dio por buena una versión que no arranca"
grep -q "se volvió a $second" "$work/deploy.log" || fail "no volvió a $second"
[ "$(running)" = "api:$second" ] || fail "quedó corriendo $(running)"
! rollback || fail "el rollback debía negarse tras un despliegue que no se completó"

echo "== 5. tercera versión buena: se conservan dos imágenes"
sed -i '/no-existe.js/d' "$work/repo/docker-compose.yml"
new_version "version 5"
commit "version 5"
deploy || fail "el despliegue tras el fallo"
third=$(tag)
[ "$(running)" = "api:$third" ] || fail "corre $(running)"
kept=$(on_server "docker images api --format '{{.Tag}}' | sort")
expected=$(printf '%s\n%s\n' "$second" "$third" | sort)
[ "$kept" = "$expected" ] || fail "quedaron las imágenes: $kept"
rollback || fail "el rollback final"
[ "$(running)" = "api:$second" ] || fail "el rollback dejó $(running)"

echo "== 6. otra huella, no se conecta"
sed -i 's|"hostKeyFingerprint": "SHA256:[^"]*"|"hostKeyFingerprint": "SHA256:otra"|' "$spec"
commit "huella cambiada"
! deploy || fail "aceptó un servidor con otra huella"
grep -q "la huella de" "$work/deploy.log" || fail "falló por otra cosa"
[ "$(running)" = "api:$second" ] || fail "cambió lo que corre"

echo "Correcto: los seis escenarios."
echo "Borra el clon $work cuando termines."
