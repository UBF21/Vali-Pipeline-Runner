//! Acciones de AWS como scripts `sh`. Leen el ambiente de variables `VALI_*`.
//!
//! Dos etiquetas en cada revisión sostienen el rollback: `vali:previous`, la última que sí funcionó,
//! y `vali:healthy`, que solo se pone cuando el despliegue se completa.

/// Imagen del commit en ECR.
const IMAGE: &str = r#"registry="$VALI_AWS_ACCOUNT.dkr.ecr.$VALI_AWS_REGION.amazonaws.com"
image="$registry/$VALI_ECR_REPOSITORY:sha-$VALI_SHORT_SHA""#;

const PUBLISH: &str = r#"if aws ecr describe-images --repository-name "$VALI_ECR_REPOSITORY" \
  --image-ids "imageTag=sha-$VALI_SHORT_SHA" >/dev/null 2>&1; then
  echo "$image ya está publicada"
else
  aws ecr get-login-password | docker login --username AWS --password-stdin "$registry"
  docker tag "$local_image" "$image"
  docker push "$image"
fi"#;

/// Funciones sobre el servicio de ECS.
const SERVICE: &str = r#"service() {
  aws ecs describe-services --cluster "$VALI_ECS_CLUSTER" --services "$VALI_ECS_SERVICE" --query "$1" --output text
}
tag() {
  aws ecs describe-task-definition --task-definition "$1" --include TAGS \
    --query "tags[?key=='$2'] | [0].value" --output text
}
current=$(service 'services[0].taskDefinition')
case "$current" in
  arn:*) ;;
  *) echo "no existe el servicio $VALI_ECS_SERVICE en $VALI_ECS_CLUSTER" >&2; exit 1 ;;
esac"#;

/// `wait` también termina bien cuando ECS revierte solo: se comprueba qué revisión quedó.
const ACTIVATE: &str = r#"activate() {
  aws ecs update-service --cluster "$VALI_ECS_CLUSTER" --service "$VALI_ECS_SERVICE" \
    --task-definition "$1" >/dev/null
  aws ecs wait services-stable --cluster "$VALI_ECS_CLUSTER" --services "$VALI_ECS_SERVICE"
  query="services[0].deployments[?status=='PRIMARY'] | [0].[taskDefinition, rolloutState]"
  state=$(service "$query")
  # Puede tardar un poco en darse por completado
  tries=0
  while [ "${state##*IN_PROGRESS}" != "$state" ] && [ "$tries" -lt 30 ]; do
    sleep 10
    tries=$((tries + 1))
    state=$(service "$query")
  done
  if [ "$state" != "$(printf '%s\t%s' "$1" COMPLETED)" ]; then
    echo "la revisión no quedó activa: $state" >&2
    exit 1
  fi
}"#;

/// Deja en `$next` la definición actual con la imagen del commit.
const NEXT_DEFINITION: &str = r#"next=$(mktemp)
definition=$(aws ecs describe-task-definition --task-definition "$current" --query taskDefinition --output json)
printf '%s' "$definition" |
  jq --arg image "$image" --arg repository "$registry/$VALI_ECR_REPOSITORY" '
    def ours: .image | startswith($repository + ":") or startswith($repository + "@");
    if any(.containerDefinitions[]; ours) then . else error("ningún contenedor usa " + $repository) end
    | .containerDefinitions |= map(if ours then .image = $image else . end)
    | del(.taskDefinitionArn, .revision, .status, .requiresAttributes, .compatibilities,
          .registeredAt, .registeredBy, .deregisteredAt)' >"$next"
running=$(aws ecs describe-task-definition --task-definition "$current" \
  --query "length(taskDefinition.containerDefinitions[?image=='$image'])" --output text)"#;

/// A dónde volver: la actual solo si funciona; si quedó a medias, la última que sí lo hizo.
const REGISTER: &str = r#"previous=$current
rollout=$(service "services[0].deployments[?status=='PRIMARY'] | [0].rolloutState")
[ "$rollout" = COMPLETED ] || previous=$(tag "$current" vali:previous)
register() {
  case "$previous" in
    arn:*) set -- --tags "key=vali:previous,value=$previous" ;;
    *) set -- ;;
  esac
  aws ecs register-task-definition --cli-input-json "file://$next" "$@" \
    --query taskDefinition.taskDefinitionArn --output text
}"#;

const DEPLOY: &str = r#"if [ "$running" != 0 ]; then
  echo "$image ya está desplegada"
  activate "$current"
else
  new=$(register)
  echo "antes: $current"
  echo "ahora: $new"
  activate "$new"
  aws ecs tag-resource --resource-arn "$new" --tags key=vali:healthy,value=true
fi"#;

const MIGRATE: &str = r#"# La revisión de la migración no se despliega: sin etiqueta, para que rollback no la tome por un intento fallido
previous=
new=$(register)
network=$(aws ecs describe-services --cluster "$VALI_ECS_CLUSTER" --services "$VALI_ECS_SERVICE" \
  --query 'services[0].networkConfiguration' --output json)
container=$(jq -r --arg image "$image" 'first(.containerDefinitions[] | select(.image == $image)).name' "$next")
overrides=$(jq -cn --arg name "$container" --arg command "$command" \
  '{containerOverrides: [{name: $name, command: ["sh", "-c", $command]}]}')
set -- --cluster "$VALI_ECS_CLUSTER" --task-definition "$new" --overrides "$overrides" --launch-type FARGATE
[ "$network" = null ] || set -- "$@" --network-configuration "$network"
task=$(aws ecs run-task "$@" --query 'tasks[0].taskArn' --output text)
# `wait tasks-stopped` se rinde a los 10 minutos con la migración en marcha; aquí manda el límite del stage
status=
while [ "$status" != STOPPED ]; do
  sleep 6
  status=$(aws ecs describe-tasks --cluster "$VALI_ECS_CLUSTER" --tasks "$task" \
    --query 'tasks[0].lastStatus' --output text)
done
code=$(aws ecs describe-tasks --cluster "$VALI_ECS_CLUSTER" --tasks "$task" \
  --query "tasks[0].containers[?name=='$container'] | [0].exitCode" --output text)
[ "$code" = 0 ] || { echo "la migración terminó con $code; revisa los logs de la tarea $task" >&2; exit 1; }"#;

/// Si ECS ya revirtió un despliegue fallido, volver «a la anterior» sería retroceder dos versiones.
const ROLLBACK: &str = r#"previous=$(tag "$current" vali:previous)
case "$previous" in
  arn:*) ;;
  *) echo "$current no tiene una revisión anterior conocida (etiqueta vali:previous)" >&2; exit 1 ;;
esac
family=${current##*/}
revisions=$(aws ecs list-task-definitions --family-prefix "${family%:*}" --sort DESC --max-items 1 \
  --query 'taskDefinitionArns[0]' --output text)
newest=$(printf '%s\n' "$revisions" | head -n 1)
if [ "$newest" != "$current" ]; then
  newest_previous=$(tag "$newest" vali:previous)
  newest_healthy=$(tag "$newest" vali:healthy)
  if [ "$newest_previous" = "$current" ] && [ "$newest_healthy" != true ]; then
    echo "el último despliegue ($newest) no se completó y el servicio ya está en la versión de antes" >&2
    exit 1
  fi
fi
echo "antes: $current"
echo "ahora: $previous"
activate "$previous""#;

pub(super) fn publish(local_image: &str) -> String {
    [IMAGE, &format!("local_image={local_image}"), PUBLISH].join("\n")
}

pub(super) fn deploy() -> String {
    [IMAGE, SERVICE, ACTIVATE, NEXT_DEFINITION, REGISTER, DEPLOY].join("\n")
}

/// `command` llega ya entrecomillado.
pub(super) fn migrate(command: &str) -> String {
    [IMAGE, &format!("command={command}"), SERVICE, NEXT_DEFINITION, REGISTER, MIGRATE].join("\n")
}

pub(super) fn rollback() -> String {
    [SERVICE, ACTIVATE, ROLLBACK].join("\n")
}
