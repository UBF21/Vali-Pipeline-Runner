//! Acciones sobre una VPS con Docker Compose, como scripts `sh` que hablan por SSH.
//!
//! En el servidor, `<remotePath>/.vali/` guarda la versión que corre (`current`), la que no llegó a
//! arrancar (`failed`) y por cada una su compose, su imagen y a cuál volver.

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

/// Cómo se llama a compose en el servidor para una versión concreta.
const COMPOSE: &str = r#"state="$VALI_REMOTE_PATH/.vali"
compose() {
  version=$1
  shift
  IMAGE_TAG="$version" docker compose --project-directory "$VALI_REMOTE_PATH" -f "$state/releases/$version.yml" "$@"
}"#;

/// Guarda el compose de este commit y comprueba que use su imagen.
const PREPARE: &str = r#"mkdir -p "$state/releases"
release="$state/releases/$VALI_TAG"
printf '%s\n' "$compose_yaml" >"$release.yml"
compose "$VALI_TAG" config --images "$VALI_SERVICE" | grep -qxF "$image" || {
  echo "en el compose, '$VALI_SERVICE' debe usar image: ${image%:*}:\${IMAGE_TAG}" >&2
  exit 1
}"#;

const LOGIN: &str = r#"if [ -n "$VALI_REGISTRY_USER" ]; then
  DOCKER_CONFIG=$(mktemp -d)
  export DOCKER_CONFIG
  trap 'rm -rf "$DOCKER_CONFIG"' EXIT
  printf '%s' "$VALI_REGISTRY_PASSWORD" |
    docker login "$VALI_REGISTRY_URL" --username "$VALI_REGISTRY_USER" --password-stdin >/dev/null
fi"#;

const PULL: &str = r#"compose "$VALI_TAG" pull "$VALI_SERVICE""#;

const PRESENT: &str = r#"docker image inspect "$image" >/dev/null 2>&1 || {
  echo "$image no está en el servidor: falta PublishImage" >&2
  exit 1
}"#;

const MIGRATE: &str = r#"printf '%s' "$image" >"$release.image"
code=0
compose "$VALI_TAG" run --rm -T "$VALI_SERVICE" sh -c "$command" || code=$?
[ "$code" = 0 ] || { echo "la migración terminó con $code" >&2; exit 1; }"#;

/// Si la versión nueva no arranca se vuelve sola a la que funcionaba.
const ACTIVATE: &str = r#"printf '%s' "$image" >"$release.image"
current=$(cat "$state/current" 2>/dev/null || true)
if compose "$VALI_TAG" up -d --no-build --wait --wait-timeout 120 $policy "$VALI_SERVICE"; then
  [ "$current" = "$VALI_TAG" ] || printf '%s' "$current" >"$release.previous"
  printf '%s' "$VALI_TAG" >"$state/current"
  rm -f "$state/failed"
  echo "antes: ${current:-nada}"
  echo "ahora: $VALI_TAG"
else
  compose "$VALI_TAG" logs --tail 30 "$VALI_SERVICE" >&2 || true
  printf '%s' "$VALI_TAG" >"$state/failed"
  if [ -n "$current" ] && [ "$current" != "$VALI_TAG" ]; then
    compose "$current" up -d --no-build --wait $policy "$VALI_SERVICE" && echo "se volvió a $current" >&2
  fi
  echo "$VALI_TAG no llegó a arrancar" >&2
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
if [ -f "$state/failed" ]; then
  echo "el último despliegue ($(cat "$state/failed")) no se completó y el servidor ya está en la versión de antes" >&2
  exit 1
fi
previous=$(cat "$state/releases/$current.previous" 2>/dev/null || true)
if [ -z "$previous" ] || [ ! -f "$state/releases/$previous.yml" ]; then
  echo "$current no tiene una versión anterior conocida" >&2
  exit 1
fi
if ! compose "$previous" up -d --no-build --wait --wait-timeout 120 "$VALI_SERVICE"; then
  compose "$current" up -d --no-build --wait "$VALI_SERVICE" || true
  echo "$previous no llegó a arrancar; se volvió a $current" >&2
  exit 1
fi
printf '%s' "$previous" >"$state/current"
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
    format!("VALI_TAG=\"sha-$VALI_SHORT_SHA\"\nimage=\"{repository}:$VALI_TAG\"")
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
