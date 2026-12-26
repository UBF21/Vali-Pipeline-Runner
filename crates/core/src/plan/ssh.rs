//! Acciones sobre una VPS con Docker Compose, como scripts `sh` que hablan por SSH.
//!
//! En el servidor, `<remotePath>/.vali/` guarda la versión que corre (`current`), la que no llegó a
//! arrancar (`failed`), un cambio sin terminar (`pending`) y por versión su compose, su imagen y a cuál
//! volver. La etiqueta lleva el ambiente: podar uno no borra imágenes que otro necesita.

use std::collections::BTreeMap;

use crate::spec::{Environment, Identity, Registry, Target};

/// La llave llega en `VALI_SSH_KEY` y solo se acepta el servidor con la huella ed25519 del spec.
const CONNECT: &str = r##": "${VALI_SSH_KEY:?falta la llave SSH}"
umask 077
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
printf '%s\n' "$VALI_SSH_KEY" >"$work/key"
# Una sola conexión: OpenSSH castiga a quien abre varias sin autenticarse
ssh-keyscan -t ed25519 -p "$VALI_SSH_PORT" "$VALI_SSH_HOST" >"$work/scan" 2>/dev/null || true
[ -s "$work/scan" ] || { echo "no responde SSH en $VALI_SSH_HOST:$VALI_SSH_PORT" >&2; exit 1; }
: >"$work/known"
while IFS= read -r line; do
  case "$line" in '#'* | '') continue ;; esac
  found=$(printf '%s\n' "$line" | ssh-keygen -lf - | cut -d ' ' -f 2)
  [ "$found" != "$VALI_SSH_FINGERPRINT" ] || printf '%s\n' "$line" >>"$work/known"
done <"$work/scan"
[ -s "$work/known" ] || { echo "la huella de $VALI_SSH_HOST no es $VALI_SSH_FINGERPRINT" >&2; exit 1; }
server() {
  ssh -i "$work/key" -p "$VALI_SSH_PORT" -o UserKnownHostsFile="$work/known" -o StrictHostKeyChecking=yes \
    -o BatchMode=yes -o ConnectTimeout=20 -o ServerAliveInterval=30 "$VALI_SSH_USER@$VALI_SSH_HOST" "$@"
}"##;

/// Las variables y el script viajan por la entrada: nada de esto aparece en los argumentos.
const REMOTE: &str = r#"quote() { printf "'%s'" "$(printf '%s' "$1" | sed "s/'/'\\\\''/g")"; }
remote() {
  {
    for name in "$@"; do
      eval "value=\${$name-}"
      printf '%s=%s\n' "$name" "$(quote "$value")"
    done
    # En una función, para que ningún comando se coma el resto del script
    printf 'main() {\n%s\n}\nmain </dev/null\n' "$script"
  } | server sh -eu -s
}"#;

/// Cómo se llama a compose en el servidor, con un solo despliegue a la vez y el estado escrito entero.
const COMPOSE: &str = r#"state="$VALI_REMOTE_PATH/.vali"
mkdir -p "$state/releases"
exec 9>"$state/lock"
flock -n 9 || { echo "hay otro despliegue en curso en este servidor" >&2; exit 1; }
# Si se corta la conexión, el script termina de decidir qué queda corriendo
trap '' PIPE HUP
put() { printf '%s' "$2" >"$1.tmp" && mv "$1.tmp" "$1"; }
compose() {
  version=$1
  shift
  IMAGE_TAG="$version" docker compose --project-directory "$VALI_REMOTE_PATH" -f "$state/releases/$version.yml" "$@"
}
up() {
  wanted=$1
  shift
  compose "$wanted" up -d --no-build --wait --wait-timeout 120 "$@" "$VALI_SERVICE"
}"#;

/// Guarda el compose de este commit y comprueba que use su imagen.
const PREPARE: &str = r#"release="$state/releases/$VALI_TAG"
printf '%s\n' "$compose_yaml" >"$release.yml"
compose "$VALI_TAG" config --images "$VALI_SERVICE" | grep -qxF "$image" || {
  echo "en el compose, '$VALI_SERVICE' debe usar image: ${image%:*}:\${IMAGE_TAG}" >&2
  exit 1
}"#;

/// La sesión del registro va en una copia de la configuración, con los plugins y contextos a mano.
const LOGIN: &str = r#"if [ -n "$VALI_REGISTRY_USER" ]; then
  config=$(mktemp -d)
  trap 'rm -rf "$config"' EXIT
  own="${DOCKER_CONFIG:-$HOME/.docker}"
  [ ! -f "$own/config.json" ] || cp "$own/config.json" "$config/"
  for part in cli-plugins contexts; do
    [ ! -e "$own/$part" ] || ln -s "$own/$part" "$config/$part"
  done
  export DOCKER_CONFIG="$config"
  printf '%s' "$VALI_REGISTRY_PASSWORD" |
    docker login "$VALI_REGISTRY_URL" --username "$VALI_REGISTRY_USER" --password-stdin >/dev/null
fi"#;

const PULL: &str = r#"compose "$VALI_TAG" pull "$VALI_SERVICE""#;

const PRESENT: &str = r#"docker image inspect "$image" >/dev/null 2>&1 || {
  echo "$image no está en el servidor: falta PublishImage" >&2
  exit 1
}"#;

const MIGRATE: &str = r#"put "$release.image" "$image"
code=0
compose "$VALI_TAG" run --rm -T "$VALI_SERVICE" sh -c "$command" || code=$?
[ "$code" = 0 ] || { echo "la migración terminó con $code" >&2; exit 1; }"#;

/// `pending` queda mientras no se sepa qué corre. Si la nueva no arranca, se vuelve a la que funcionaba.
const ACTIVATE: &str = r#"put "$release.image" "$image"
current=$(cat "$state/current" 2>/dev/null || true)
put "$state/pending" "$VALI_TAG"
if up "$VALI_TAG" $policy; then
  [ "$current" = "$VALI_TAG" ] || put "$release.previous" "$current"
  put "$state/current" "$VALI_TAG"
  rm -f "$state/pending" "$state/failed"
  echo "antes: ${current:-nada}"
  echo "ahora: $VALI_TAG"
else
  echo "$VALI_TAG no llegó a arrancar; mira 'docker compose logs' en el servidor" >&2
  if [ -z "$current" ] || [ "$current" = "$VALI_TAG" ]; then
    rm -f "$state/pending"
  elif up "$current" $policy; then
    put "$state/failed" "$VALI_TAG"
    rm -f "$state/pending"
    echo "se volvió a $current" >&2
  else
    echo "tampoco se pudo volver a $current: el servicio puede estar caído; rollback lo reintenta" >&2
  fi
  exit 1
fi"#;

/// Se guardan la actual y las anteriores a ella hasta completar `keepVersions`.
const PRUNE: &str = r#"kept=" $VALI_TAG "
version=$VALI_TAG
count=1
while [ "$count" -lt "$VALI_KEEP" ]; do
  version=$(cat "$state/releases/$version.previous" 2>/dev/null || true)
  [ -n "$version" ] || break
  kept="$kept$version "
  count=$((count + 1))
done
for file in "$state"/releases/*.yml; do
  old=${file##*/}
  old=${old%.yml}
  case "$kept" in *" $old "*) continue ;; esac
  [ ! -f "$state/releases/$old.image" ] || docker image rm "$(cat "$state/releases/$old.image")" >/dev/null 2>&1 || true
  rm -f "$state/releases/$old.yml" "$state/releases/$old.image" "$state/releases/$old.previous"
done"#;

const ROLLBACK: &str = r#"current=$(cat "$state/current" 2>/dev/null) || { echo "no hay nada desplegado" >&2; exit 1; }
if [ -f "$state/pending" ]; then
  echo "el cambio a $(cat "$state/pending") quedó a medias; se reactiva $current"
  up "$current" --pull never || { echo "$current no arrancó: el servicio puede estar caído" >&2; exit 1; }
  rm -f "$state/pending"
  exit 0
fi
if [ -f "$state/failed" ]; then
  echo "el último despliegue ($(cat "$state/failed")) no se completó y el servidor ya está en la versión de antes" >&2
  exit 1
fi
previous=$(cat "$state/releases/$current.previous" 2>/dev/null || true)
if [ -z "$previous" ] || [ ! -f "$state/releases/$previous.yml" ]; then
  echo "$current no tiene una versión anterior conocida" >&2
  exit 1
fi
put "$state/pending" "$previous"
if ! up "$previous" --pull never; then
  if up "$current" --pull never; then
    rm -f "$state/pending"
    echo "$previous no llegó a arrancar; se volvió a $current" >&2
  else
    echo "$previous no llegó a arrancar y tampoco $current: el servicio puede estar caído" >&2
  fi
  exit 1
fi
put "$state/current" "$previous"
rm -f "$state/pending"
echo "antes: $current"
echo "ahora: $previous""#;

const SENT: &str = "VALI_REMOTE_PATH VALI_SERVICE VALI_TAG image compose_yaml";
const REGISTRY_SENT: &str = "VALI_REGISTRY_URL VALI_REGISTRY_USER VALI_REGISTRY_PASSWORD";

pub(super) fn variables(environment: &Environment) -> BTreeMap<String, String> {
    let mut variables = BTreeMap::new();
    let mut set = |name: &str, value: String| variables.insert(name.to_owned(), value);
    if let Identity::Ssh { host, port, user, host_key_fingerprint, .. } = &environment.identity {
        set("VALI_SSH_HOST", host.clone());
        set("VALI_SSH_PORT", port.to_string());
        set("VALI_SSH_USER", user.clone());
        set("VALI_SSH_FINGERPRINT", host_key_fingerprint.clone());
    }
    if let Target::SshCompose { remote_path, compose_file, service } = &environment.target {
        set("VALI_REMOTE_PATH", remote_path.clone());
        set("VALI_COMPOSE_FILE", compose_file.clone());
        set("VALI_SERVICE", service.clone());
    }
    match &environment.registry {
        Registry::SshTransfer { keep_versions } => {
            set("VALI_KEEP", keep_versions.to_string());
        }
        Registry::Private { url, repository, username, .. } => {
            set("VALI_KEEP", "3".into());
            set("VALI_REGISTRY_URL", url.clone());
            set("VALI_REGISTRY_REPOSITORY", repository.clone());
            set("VALI_REGISTRY_USER", username.clone().unwrap_or_default());
        }
        Registry::Ecr { .. } | Registry::Acr { .. } => {}
    }
    variables
}

fn private(environment: &Environment) -> bool {
    matches!(environment.registry, Registry::Private { .. })
}

/// Cómo se llama la imagen de este commit en el servidor.
fn reference(environment: &Environment, name: &str) -> String {
    let repository = match private(environment) {
        true => "$VALI_REGISTRY_URL/$VALI_REGISTRY_REPOSITORY",
        false => name,
    };
    format!("VALI_TAG=\"$VALI_ENVIRONMENT-sha-$VALI_SHORT_SHA\"\nimage=\"{repository}:$VALI_TAG\"")
}

pub(super) fn publish(environment: &Environment, name: &str, local_image: &str) -> String {
    let head = format!("{}\nlocal_image={local_image}", reference(environment, name));
    if private(environment) {
        let push = r#"if [ -n "$VALI_REGISTRY_USER" ]; then
  printf '%s' "$VALI_REGISTRY_PASSWORD" |
    docker login "$VALI_REGISTRY_URL" --username "$VALI_REGISTRY_USER" --password-stdin
fi
if docker manifest inspect "$image" >/dev/null 2>&1; then
  echo "$image ya está publicada"
else
  docker tag "$local_image" "$image"
  docker push "$image"
fi"#;
        return [&head, push].join("\n");
    }
    let transfer = r#"if server docker image inspect "$image" >/dev/null 2>&1; then
  echo "$image ya está en el servidor"
else
  docker tag "$local_image" "$image"
  docker save -o "$work/image.tar" "$image"
  gzip "$work/image.tar"
  echo "enviando $image ($(du -h "$work/image.tar.gz" | cut -f 1))"
  server docker load <"$work/image.tar.gz"
fi"#;
    [&head, CONNECT, transfer].join("\n")
}

/// El script remoto, entre comillas, y su envío.
fn send(environment: &Environment, script: &[&str], names: &str) -> String {
    let script = script.join("\n").replace('\'', r"'\''");
    let registry = if private(environment) { REGISTRY_SENT } else { "" };
    format!("script='{script}'\nremote {names} {registry}")
}

fn on_server(environment: &Environment, name: &str, head: &str, then: &[&str], extra: &str) -> String {
    let available = if private(environment) { [LOGIN, PULL].join("\n") } else { PRESENT.to_owned() };
    let script: Vec<&str> = [COMPOSE, PREPARE, &available].into_iter().chain(then.iter().copied()).collect();
    let compose = r#"compose_yaml=$(cat "$VALI_COMPOSE_FILE")"#;
    let send = send(environment, &script, &format!("{SENT} {extra}"));
    [&reference(environment, name), head, compose, CONNECT, REMOTE, &send].join("\n")
}

pub(super) fn deploy(environment: &Environment, name: &str) -> String {
    // Sin registro, el servidor no debe intentar descargar nada
    let policy = if private(environment) { "policy=" } else { "policy='--pull never'" };
    on_server(environment, name, policy, &[ACTIVATE, PRUNE], "policy VALI_KEEP")
}

/// `command` llega ya entrecomillado.
pub(super) fn migrate(environment: &Environment, name: &str, command: &str) -> String {
    on_server(environment, name, &format!("command={command}"), &[MIGRATE], "command")
}

pub(super) fn rollback() -> String {
    let script = [COMPOSE, ROLLBACK].join("\n").replace('\'', r"'\''");
    let send = format!("script='{script}'\nremote VALI_REMOTE_PATH VALI_SERVICE");
    [CONNECT, REMOTE, &send].join("\n")
}
