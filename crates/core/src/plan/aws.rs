//! Acciones de AWS como scripts `sh`. Leen el ambiente de variables `VALI_*`.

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
aws ecs describe-task-definition --task-definition "$current" --query taskDefinition --output json |
  jq --arg image "$image" --arg repository "$registry/$VALI_ECR_REPOSITORY" '
    def ours: .image | startswith($repository + ":") or startswith($repository + "@");
    if any(.containerDefinitions[]; ours) then . else error("ningún contenedor usa " + $repository) end
    | .containerDefinitions |= map(if ours then .image = $image else . end)
    | del(.taskDefinitionArn, .revision, .status, .requiresAttributes, .compatibilities,
          .registeredAt, .registeredBy, .deregisteredAt)' >"$next"
running=$(aws ecs describe-task-definition --task-definition "$current" \
  --query "length(taskDefinition.containerDefinitions[?image=='$image'])" --output text)"#;

const REGISTER: &str = r#"register() {
  aws ecs register-task-definition --cli-input-json "file://$next" --tags "key=vali:previous,value=$current" \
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
fi"#;

const MIGRATE: &str = r#"new=$(register)
network=$(aws ecs describe-services --cluster "$VALI_ECS_CLUSTER" --services "$VALI_ECS_SERVICE" \
  --query 'services[0].networkConfiguration' --output json)
container=$(jq -r --arg image "$image" 'first(.containerDefinitions[] | select(.image == $image)).name' "$next")
overrides=$(jq -cn --arg name "$container" --arg command "$command" \
  '{containerOverrides: [{name: $name, command: ["sh", "-c", $command]}]}')
set -- --cluster "$VALI_ECS_CLUSTER" --task-definition "$new" --overrides "$overrides" --launch-type FARGATE
[ "$network" = null ] || set -- "$@" --network-configuration "$network"
task=$(aws ecs run-task "$@" --query 'tasks[0].taskArn' --output text)
aws ecs wait tasks-stopped --cluster "$VALI_ECS_CLUSTER" --tasks "$task"
code=$(aws ecs describe-tasks --cluster "$VALI_ECS_CLUSTER" --tasks "$task" \
  --query "tasks[0].containers[?name=='$container'] | [0].exitCode" --output text)
[ "$code" = 0 ] || { echo "la migración terminó con $code; revisa los logs de la tarea $task" >&2; exit 1; }"#;

const ROLLBACK: &str = r#"previous=$(aws ecs describe-task-definition --task-definition "$current" --include TAGS \
  --query "tags[?key=='vali:previous'] | [0].value" --output text)
case "$previous" in
  arn:*) ;;
  *) echo "$current no tiene una revisión anterior conocida (etiqueta vali:previous)" >&2; exit 1 ;;
esac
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
