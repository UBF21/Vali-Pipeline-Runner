//! Acciones de Azure como scripts `sh` contra la API de Resource Manager. Leen variables `VALI_*`.
//!
//! La sesión de `az` de Windows no se puede llevar al contenedor: la máquina entrega dos tokens
//! temporales. Dos etiquetas de la aplicación sostienen el rollback: `vali-previous`, la última imagen
//! que funcionó, y `vali-failed`, la que se intentó y no arrancó.

const IMAGE: &str = r#"image="$VALI_ACR_SERVER/$VALI_ACR_REPOSITORY:sha-$VALI_SHORT_SHA""#;

/// El usuario fijo con el que ACR acepta un token.
const PUBLISH: &str = r#"printf '%s' "$VALI_ACR_TOKEN" |
  docker login "$VALI_ACR_SERVER" --username 00000000-0000-0000-0000-000000000000 --password-stdin
if docker manifest inspect "$image" >/dev/null 2>&1; then
  echo "$image ya está publicada"
else
  docker tag "$local_image" "$image"
  docker push "$image"
fi"#;

/// El token entra por la entrada de `curl`, nunca en sus argumentos. Solo las lecturas se reintentan.
const API: &str = r#"arm() {
  method=$1
  url="$VALI_ARM_URL/subscriptions/$VALI_AZURE_SUBSCRIPTION/resourceGroups/$VALI_AZURE_GROUP/providers/Microsoft.App/$2?api-version=2026-07-01"
  if [ -n "${3:-}" ]; then set -- -H 'Content-Type: application/json' --data-binary "@$3"; else set --; fi
  [ "$method" != GET ] || set -- --retry 3 --retry-delay "${VALI_AZURE_RETRY:-5}" --retry-all-errors
  answer=$(mktemp)
  if printf 'header = "Authorization: Bearer %s"\n' "$VALI_AZURE_TOKEN" |
    curl --config - --fail-with-body --silent --show-error --max-time 60 -o "$answer" -X "$method" "$@" "$url"; then
    cat "$answer"
  else
    cat "$answer" >&2
    echo >&2
    return 1
  fi
}
field() { printf '%s' "$1" | jq -r "$2 // empty"; }"#;

/// Dentro de `if` y `||` el shell no se detiene solo ante un error: cada paso se comprueba a mano.
const APP: &str = r#"repository="$VALI_ACR_SERVER/$VALI_ACR_REPOSITORY"
ours='def ours: .image | startswith($repository + ":") or startswith($repository + "@");'
read_app() {
  app=$(arm GET "containerApps/$VALI_AZURE_APP") || return 1
  current=$(printf '%s' "$app" |
    jq -r --arg repository "$repository" "$ours"' first(.properties.template.containers[] | select(ours).image) // empty') || return 1
  [ -n "$current" ] || { echo "ningún contenedor de $VALI_AZURE_APP usa $repository" >&2; return 1; }
  state=$(field "$app" .properties.provisioningState)
  revision=$(field "$app" .properties.latestRevisionName)
  ready=$(field "$app" .properties.latestReadyRevisionName)
}
# Con varias revisiones activas, una lista no significa que reciba tráfico
single_revision() {
  mode=$(field "$app" .properties.configuration.activeRevisionsMode)
  case "$mode" in
    "" | Single) ;;
    *) echo "$VALI_AZURE_APP está en modo de revisiones $mode; solo se admite Single" >&2; exit 1 ;;
  esac
}
healthy() { [ "$state" = Succeeded ] && [ "$revision" = "$ready" ]; }
# patch_app <cuerpo jq> <imagen> <anterior> <fallida>: las etiquetas viajan completas por si la API las reemplaza
patch_app() {
  body=$(mktemp)
  printf '%s' "$app" | jq --arg repository "$repository" --arg image "$2" --arg previous "$3" --arg failed "$4" \
    "$ours {tags: ((.tags // {}) + {\"vali-previous\": \$previous, \"vali-failed\": \$failed})} $1" >"$body" || return 1
  arm PATCH "containerApps/$VALI_AZURE_APP" "$body" >/dev/null
}
TEMPLATE='+ {properties: {template: (.properties.template | del(.revisionSuffix)
  | .containers |= map(if ours then .image = $image else . end))}}'
# activate <imagen> <anterior> <fallida>. 0: sirve; 1: no arrancó; 2: no se sabe, no se toca más
activate() {
  before=$revision
  if [ "$current" = "$1" ]; then
    # Un despliegue interrumpido: la misma plantilla no crea otra revisión, solo queda esperar
    before=
  else
    patch_app "$TEMPLATE" "$1" "$2" "$3" || return 2
  fi
  tries=0
  seen=2
  while :; do
    if read_app; then
      seen=1
      if [ "$current" = "$1" ] && [ "$revision" != "$before" ]; then
        healthy && return 0
        case "$state" in Failed | Canceled) return 1 ;; esac
      fi
    else
      seen=2
    fi
    tries=$((tries + 1))
    [ "$tries" -lt "${VALI_AZURE_TRIES:-48}" ] || return "$seen"
    sleep "${VALI_AZURE_WAIT:-10}"
  done
}
unknown() {
  echo "no se pudo confirmar el cambio en $VALI_AZURE_APP: revisa la aplicación antes de repetir" >&2
  exit 1
}"#;

const DEPLOY: &str = r#"read_app
single_revision
if [ "$current" = "$image" ] && healthy; then
  echo "$image ya está desplegada"
  exit 0
fi
previous=$(field "$app" '.tags["vali-previous"]')
! healthy || [ "$current" = "$image" ] || previous=$current
echo "antes: $current"
echo "ahora: $image"
result=0
activate "$image" "$previous" "" || result=$?
[ "$result" != 0 ] || exit 0
[ "$result" = 1 ] || unknown
echo "la revisión nueva no quedó lista" >&2
if [ -n "$previous" ] && [ "$previous" != "$image" ]; then
  read_app || unknown
  if activate "$previous" "$previous" "$image"; then
    echo "se volvió a $previous" >&2
  else
    echo "tampoco se pudo volver a $previous: revisa la aplicación" >&2
  fi
fi
exit 1"#;

const ROLLBACK: &str = r#"read_app
single_revision
previous=$(field "$app" '.tags["vali-previous"]')
failed=$(field "$app" '.tags["vali-failed"]')
[ -z "$failed" ] || { echo "el último despliegue ($failed) falló y ya está la versión de antes" >&2; exit 1; }
[ -n "$previous" ] && [ "$previous" != "$current" ] ||
  { echo "no hay una versión anterior conocida (etiqueta vali-previous)" >&2; exit 1; }
leaving=$current
echo "antes: $leaving"
echo "ahora: $previous"
result=0
activate "$previous" "$leaving" "" || result=$?
if [ "$result" = 0 ]; then
  # Sin anterior después: repetir el rollback no debe volver a la que se acaba de quitar
  patch_app "" "$current" "" "" || echo "aviso: no se pudo limpiar la etiqueta vali-previous" >&2
  exit 0
fi
[ "$result" = 1 ] || unknown
echo "la versión anterior no quedó lista; se vuelve a $leaving" >&2
read_app || unknown
activate "$leaving" "" "$previous" || unknown
exit 1"#;

/// El job conserva sus variables y secretos; solo cambian imagen y orden. `start` nunca se repite.
const MIGRATE: &str = r#"job=$(arm GET "jobs/$VALI_AZURE_JOB")
body=$(mktemp)
printf '%s' "$job" | jq --arg repository "$VALI_ACR_SERVER/$VALI_ACR_REPOSITORY" --arg image "$image" \
  --arg command "$command" '
  def ours: .image | startswith($repository + ":") or startswith($repository + "@");
  if any(.properties.template.containers[]; ours) then . else error("ningún contenedor del job usa " + $repository) end
  | if any(.properties.template.containers[]; (.volumeMounts // []) != [])
    then error("el job monta volúmenes y una ejecución con otra imagen los perdería") else . end
  | {containers: [.properties.template.containers[]
      | if ours then .image = $image | .command = ["sh", "-c", $command] | del(.args) else . end
      | {name, image, command, args, env, resources} | with_entries(select(.value != null))]}' >"$body"
started=$(arm POST "jobs/$VALI_AZURE_JOB/start" "$body")
execution=$(field "$started" .name)
[ -n "$execution" ] || { echo "Azure no dijo qué ejecución empezó; revisa el job antes de repetir" >&2; exit 1; }
misses=0
while :; do
  # Recién creada puede no verse todavía, y una lectura puede fallar: la migración sigue en marcha
  if detail=$(arm GET "jobs/$VALI_AZURE_JOB/executions/$execution"); then
    misses=0
    status=$(field "$detail" .properties.status)
    case "$status" in
      Succeeded) break ;;
      Failed | Stopped | Degraded) echo "la migración terminó en $status; revisa la ejecución $execution" >&2; exit 1 ;;
    esac
  else
    misses=$((misses + 1))
    [ "$misses" -lt 30 ] ||
      { echo "no se puede leer la ejecución $execution y puede seguir corriendo: revísala antes de repetir" >&2; exit 1; }
  fi
  sleep "${VALI_AZURE_WAIT:-10}"
done
echo "migrado""#;

pub(super) fn publish(local_image: &str) -> String {
    [IMAGE, &format!("local_image={local_image}"), PUBLISH].join("\n")
}

pub(super) fn deploy() -> String {
    [IMAGE, API, APP, DEPLOY].join("\n")
}

/// `command` llega ya entrecomillado.
pub(super) fn migrate(command: &str) -> String {
    [IMAGE, &format!("command={command}"), API, MIGRATE].join("\n")
}

pub(super) fn rollback() -> String {
    [API, APP, ROLLBACK].join("\n")
}
