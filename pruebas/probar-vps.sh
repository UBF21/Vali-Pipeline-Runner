#!/usr/bin/env bash
# Aceptación de la etapa 0.5: un servidor SIN salida a internet (la imagen viaja por SSH), con
# despliegue, rollback y una versión que no arranca sin dejar el servicio caído.
# Sin más, el servidor es un contenedor local y no toca ninguna nube. Con VPS=aws usa la instancia
# de `pruebas/vps/aws` (ya creada con Terraform) y prueba antes el caso con registro privado (ECR).
# Uso: CI_WORKDIR=C:/ruta [VPS=aws AWS_PROFILE_DEMO=<perfil>] bash pruebas/probar-vps.sh
set -euo pipefail

work="${CI_WORKDIR:?indica en CI_WORKDIR dónde crear los clones}/vali-demo-vps"
root="$(cd "$(dirname "$0")/.." && (pwd -W 2>/dev/null || pwd))"
mode="${VPS:-local}"
export MSYS_NO_PATHCONV=1 # las rutas del servidor empiezan por `/`

fail() {
  echo "FALLA: $1" >&2
  exit 1
}
wait_for() {
  tries=0
  until on_server "$2" >/dev/null 2>&1; do
    tries=$((tries + 1))
    [ "$tries" -lt 60 ] || fail "no respondió $1"
    sleep 5
  done
}

# Las dos formas de tener servidor dejan puestos host, ssh_port, web_port, user, base y fingerprint
local_server() {
  local server=vali-demo-vps
  host=host.docker.internal ssh_port=12222 web_port=18080 user=root base=/opt
  on_server() { docker exec vali-demo-vps sh -c "$1"; }
  docker build -q -t "$server" "$root/pruebas/vps" >/dev/null
  docker rm -f "$server" >/dev/null 2>&1 || true
  trap 'docker rm -f -v vali-demo-vps >/dev/null 2>&1 || true' EXIT
  docker run -d --privileged --name "$server" -e DOCKER_TLS_CERTDIR= \
    -p "$ssh_port:22" -p "$web_port:8080" "$server" >/dev/null
  ssh-keygen -q -t ed25519 -N '' -f "$work/llave"
  docker exec -i "$server" sh -c 'mkdir -p /root/.ssh && cat >/root/.ssh/authorized_keys && chmod 600 /root/.ssh/authorized_keys' <"$work/llave.pub"
  wait_for "el Docker del servidor" "docker info"
  on_server /usr/sbin/sshd
  fingerprint=$(on_server "ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub" | cut -d ' ' -f 2)
}
output() { AWS_PROFILE="$profile" terraform -chdir="$root/pruebas/vps/aws" output -raw "$1"; }
aws_server() {
  profile="${AWS_PROFILE_DEMO:?indica el perfil de AWS de pruebas en AWS_PROFILE_DEMO}"
  host=$(output host) ssh_port=22 web_port=8080 user=ubuntu base=/home/ubuntu
  fingerprint=$(output fingerprint)
  output private_key >"$work/llave"
  chmod 600 "$work/llave"
  echo "$host $(output host_public_key)" >"$work/known_hosts"
  on_server() {
    ssh -i "$work/llave" -o UserKnownHostsFile="$work/known_hosts" -o StrictHostKeyChecking=yes \
      -o BatchMode=yes -o ConnectTimeout=10 ubuntu@"$host" "$1" </dev/null
  }
  wait_for "la instalación de Docker en la instancia" "test -f /var/tmp/vali-listo && docker info"
}

cargo build -q --manifest-path "$root/Cargo.toml"
pipeline() { "$root/target/debug/vali-pipeline" --repo "$work/repo" "$@"; }

[ ! -e "$work" ] || fail "ya existe $work: bórralo antes de repetir la prueba"
mkdir -p "$work"
echo "== servidor ($mode)"
if [ "$mode" = aws ]; then aws_server; else local_server; fi

# Sin salida: ni el servidor ni sus contenedores abren conexiones hacia fuera
cut_internet() {
  local sudo=""
  [ "$user" = root ] || sudo=sudo
  out=$(on_server "ip route show default" | awk '{print $5; exit}')
  on_server "$sudo iptables -I OUTPUT -o $out -m conntrack --ctstate NEW -j DROP
    $sudo iptables -I DOCKER-USER -o $out -m conntrack --ctstate NEW -j DROP"
  ! on_server "timeout 20 docker pull -q hello-world" >/dev/null 2>&1 || fail "el servidor todavía descarga de internet"
}

git init -q --bare "$work/origin.git"
cp -r "$root/pruebas/demo-api" "$work/repo"
mkdir -p "$work/repo/.vali-pipeline"
printf '.vali-pipeline/history.db\n.vali-pipeline/secrets.*\nnode_modules/\n' >"$work/repo/.gitignore"
printf 'SMOKE_TOKEN=valor-que-no-debe-verse\n' >"$work/repo/.vali-pipeline/secrets.dev.local.env"
spec="$work/repo/.vali-pipeline/spec.json"

# configure <imagen> <registry> <carpeta remota> [secretos de más]
configure() {
  cat >"$work/repo/docker-compose.yml" <<EOF
services:
  api:
    image: $1:\${IMAGE_TAG}
    ports: ["8080:3000"]
    restart: unless-stopped
    healthcheck:
      test: ["CMD", "node", "-e", "fetch('http://localhost:3000/health').then(r=>process.exit(r.ok?0:1),()=>process.exit(1))"]
      interval: 3s
      retries: 5
EOF
  cat >"$spec" <<EOF
{
  "schemaVersion": 1,
  "name": "vali-demo-api",
  "tools": { "node": "24" },
  "triggers": [{ "event": "push", "branches": ["main"] }],
  "images": [{ "name": "api", "platform": "linux/amd64" }],
  "secrets": [${4:-}{ "name": "SMOKE_TOKEN", "source": { "kind": "native" } }],
  "environments": [{
    "name": "dev", "branch": "main", "deployEnabled": true,
    "variables": { "SMOKE_URL": "http://$host:$web_port/health" },
    "identity": { "kind": "ssh", "host": "$host", "port": $ssh_port, "user": "$user",
                  "keyPathVariable": "VALI_DEMO_KEY", "hostKeyFingerprint": "$fingerprint" },
    "registry": $2,
    "target": { "kind": "ssh-compose", "remotePath": "$3", "composeFile": "docker-compose.yml",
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
}

export VALI_DEMO_KEY="$work/llave"
git -C "$work/repo" init -q -b main
git -C "$work/repo" config core.autocrlf false
git -C "$work/repo" remote add origin "$work/origin.git"
commit() {
  git -C "$work/repo" add -A
  git -C "$work/repo" commit -qm "$1"
  git -C "$work/repo" push -q origin main
}
tag() { echo "dev-sha-$(git -C "$work/repo" rev-parse HEAD | cut -c 1-7)"; }
running() { on_server "docker ps --format '{{.Image}}'"; }
deploy() { pipeline deploy --environment=dev --force-local --verbose 2>&1 | tee "$work/deploy.log"; }
rollback() { pipeline rollback --environment=dev --force-local --verbose 2>&1 | tee "$work/rollback.log"; }
new_version() { echo "// $1" >>"$work/repo/src/server.js"; }

with_registry() {
  echo "== 0. con salida a internet: registro privado"
  local registry repository password image one
  registry=$(output registry)
  repository=$(output repository)
  image="$registry/$repository"
  password=$(aws ecr get-login-password --profile "$profile" --region "${AWS_REGION_DEMO:-us-east-1}")
  printf 'ECR_PASSWORD=%s\n' "$password" >>"$work/repo/.vali-pipeline/secrets.dev.local.env"
  configure "$image" \
    "{ \"kind\": \"private\", \"url\": \"$registry\", \"repository\": \"$repository\", \"username\": \"AWS\", \"passwordSecret\": \"ECR_PASSWORD\" }" \
    "$base/vali-demo-privado" '{ "name": "ECR_PASSWORD", "source": { "kind": "native" } }, '
  commit "registro 1"
  deploy || fail "el despliegue con registro"
  one=$(tag)
  new_version "registro 2"
  commit "registro 2"
  deploy || fail "el segundo despliegue con registro"
  [ "$(running)" = "$image:$(tag)" ] || fail "corre $(running)"
  ! grep -qF "$password" "$work/deploy.log" || fail "la contraseña del registro salió en claro"
  rollback || fail "el rollback con registro"
  [ "$(running)" = "$image:$one" ] || fail "el rollback dejó $(running)"
  ! on_server "grep -q amazonaws ~/.docker/config.json" 2>/dev/null || fail "quedó la sesión del registro en el servidor"
  on_server "docker ps -q | xargs -r docker rm -f" >/dev/null
  new_version "sin registro"
}
if [ "$mode" = aws ]; then with_registry; fi

cut_internet
configure api '{ "kind": "ssh-transfer", "keepVersions": 2 }' "$base/vali-demo"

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

echo "== 2b. un despliegue cortado a mitad: rollback reactiva la última que funcionó"
on_server "printf dev-sha-cortado >$base/vali-demo/.vali/pending"
rollback || fail "el rollback tras un corte"
grep -q "quedó a medias" "$work/rollback.log" || fail "no vio el corte"
[ "$(running)" = "api:$first" ] || fail "tras el corte quedó $(running)"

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

echo "Correcto: todos los escenarios ($mode)."
echo "Borra el clon $work cuando termines."
