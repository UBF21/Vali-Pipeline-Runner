#!/bin/sh
# Corre dentro del contenedor de `probar-azure.sh`: los scripts generados contra el ARM falso.
set -eu

node /prueba/arm-falso.js &
server=$!
trap 'kill "$server"' EXIT
until curl -sf http://127.0.0.1:8080/_estado >/dev/null; do sleep 0.2; done

export VALI_ARM_URL=http://127.0.0.1:8080 VALI_AZURE_SUBSCRIPTION=sub VALI_AZURE_GROUP=rg-ejemplo
export VALI_AZURE_APP=api-ejemplo VALI_AZURE_JOB=api-ejemplo-migrate VALI_AZURE_TOKEN=token-arm
export VALI_ACR_SERVER=acrejemplo.azurecr.io VALI_ACR_REPOSITORY=api-ejemplo
export VALI_AZURE_WAIT=0 VALI_AZURE_TRIES=8 VALI_AZURE_RETRY=1
repository=$VALI_ACR_SERVER/$VALI_ACR_REPOSITORY

# run <script> <versión> <ok|fail>
run() {
  code=0
  VALI_SHORT_SHA="$2" sh -ec "$(cat "/scripts/$1.sh")" >/tmp/salida 2>&1 || code=$?
  sed 's/^/    /' /tmp/salida
  result=ok
  [ "$code" = 0 ] || result=fail
  [ "$result" = "$3" ] || { echo "ERROR: $1 $2 debía terminar $3 y terminó $result" >&2; exit 1; }
}
# expect <filtro jq> <valor>
expect() {
  got=$(curl -sf http://127.0.0.1:8080/_estado | jq -r "$1")
  [ "$got" = "$2" ] || { echo "ERROR: $1 es '$got' y debía ser '$2'" >&2; exit 1; }
}
image='.app.properties.template.containers[0].image'

echo "== 1. primer despliegue: conserva lo ajeno y recuerda la anterior"
run deploy v2 ok
expect "$image" "$repository:sha-v2"
expect '.app.tags["vali-previous"]' "$repository:sha-v1"
expect '.app.tags.owner' equipo
expect '.app.properties.template.containers[1].image' nginx
expect '.app.properties.template.containers[0].env[0].name' PORT
expect '.log[0].properties.template | has("revisionSuffix")' false

echo "== 2. repetir el mismo commit no crea otra revisión"
run deploy v2 ok
expect '.log | length' 1

echo "== 3. rollback a la primera, y no se puede encadenar"
run rollback v2 ok
expect "$image" "$repository:sha-v1"
run rollback v2 fail
expect "$image" "$repository:sha-v1"

echo "== 4. una versión que no arranca vuelve sola, y rollback se niega"
run deploy v3 ok
run deploy v4-roto fail
expect "$image" "$repository:sha-v3"
expect '.app.tags["vali-failed"]' "$repository:sha-v4-roto"
run rollback v3 fail
expect "$image" "$repository:sha-v3"

echo "== 5. el siguiente despliegue bueno limpia la marca"
run deploy v5 ok
expect '.app.tags["vali-failed"]' ''
expect '.app.tags["vali-previous"]' "$repository:sha-v3"

echo "== 6. migración: cambia imagen y orden, conserva el entorno"
command="bun run migrate"
export command
run migrate v6 ok
expect '.job.started.containers[0].image' "$repository:sha-v6"
expect '.job.started.containers[0].command | join(" ")' "sh -c $command"
expect '.job.started.containers[0] | has("args")' false
expect '.job.started.containers[0].env[0].name' PORT
expect "$image" "$repository:sha-v5"
run migrate v7-mala fail

echo "== 7. un token que no vale detiene todo"
valid=$VALI_AZURE_TOKEN
VALI_AZURE_TOKEN=otro
run deploy v8 fail
expect "$image" "$repository:sha-v5"

fault() { curl -sf "http://127.0.0.1:8080/_falla?$1" >/dev/null; }
# El mismo valor falso de arriba, tras haberlo cambiado en el escenario 7
VALI_AZURE_TOKEN=$valid

echo "== 8. lecturas que fallan a mitad no pierden la cuenta"
fault get=5
run deploy v8 ok
expect "$image" "$repository:sha-v8"
fault get=6
run deploy v9-roto fail
expect "$image" "$repository:sha-v8"

echo "== 9. un cambio rechazado no marca nada ni intenta revertir"
fault patch=1
run deploy v10 fail
expect "$image" "$repository:sha-v8"
expect '.app.tags["vali-failed"]' "$repository:sha-v9-roto"
expect '.app.tags["vali-previous"]' "$repository:sha-v8"

echo "== 10. repetir un despliegue cortado espera a la revisión que ya existe"
# El cambio que un script dejó enviado antes de que lo cortaran
curl -sf "$VALI_ARM_URL/_estado" | jq --arg image "$repository:sha-v11" --arg previous "$repository:sha-v8" '
  {tags: (.app.tags + {"vali-previous": $previous, "vali-failed": ""}),
   properties: {template: (.app.properties.template | .containers[0].image = $image)}}' >/tmp/cortado.json
printf 'header = "Authorization: Bearer %s"\n' "$valid" | curl --config - -sf -X PATCH --data-binary @/tmp/cortado.json \
  "$VALI_ARM_URL/subscriptions/sub/resourceGroups/rg-ejemplo/providers/Microsoft.App/containerApps/api-ejemplo"
sent=$(curl -sf "$VALI_ARM_URL/_estado" | jq '.log | length')
run deploy v11 ok
expect "$image" "$repository:sha-v11"
expect '.log | length' "$sent"
expect '.app.tags["vali-previous"]' "$repository:sha-v8"

echo "== 11. si la anterior no arranca, el rollback se deshace"
run deploy v12 ok
fault "romper=$repository:sha-v11"
run rollback v12 fail
expect "$image" "$repository:sha-v12"
expect '.app.tags["vali-failed"]' "$repository:sha-v11"

echo "== 12. varias revisiones activas: no se toca"
fault modo=Multiple
run deploy v13 fail
expect "$image" "$repository:sha-v12"
fault modo=Single

echo "== 13. la ejecución del job tarda en verse"
fault execution=5
run migrate v14 ok

echo "OK: todos los escenarios contra el Azure simulado"
