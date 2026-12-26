#!/usr/bin/env bash
# Aceptación de la etapa 0.4: Terraform, migraciones, secreto, prueba de humo, despliegue y rollback,
# y además que una migración fallida o un plan que reemplaza no toquen lo que está corriendo.
# Antes hay que crear la infraestructura de `pruebas/aws` con Terraform.
# Uso: AWS_PROFILE_DEMO=<perfil> CI_WORKDIR=C:/ruta bash pruebas/probar-aws.sh
set -euo pipefail

profile="${AWS_PROFILE_DEMO:?indica el perfil de AWS de pruebas en AWS_PROFILE_DEMO}"
work="${CI_WORKDIR:?indica en CI_WORKDIR dónde crear los clones}/vali-demo-aws"
region="${AWS_REGION_DEMO:-us-east-1}"
root="$(cd "$(dirname "$0")/.." && (pwd -W 2>/dev/null || pwd))"
export MSYS_NO_PATHCONV=1 # los nombres de parámetros empiezan por `/`

cloud() { aws --profile "$profile" --region "$region" "$@"; }
output() { terraform -chdir="$root/pruebas/aws" output -raw "$1"; }
fail() {
  echo "FALLA: $1" >&2
  exit 1
}

account=$(cloud sts get-caller-identity --query Account --output text)
url=$(output url)
bucket=$(output state_bucket)
token=$(cloud secretsmanager get-secret-value --secret-id vali-demo/smoke --query SecretString --output text)

cargo build -q --manifest-path "$root/Cargo.toml"
pipeline() { "$root/target/debug/vali-pipeline" --repo "$work/repo" "$@"; }

[ ! -e "$work" ] || fail "ya existe $work: bórralo antes de repetir la prueba"
mkdir -p "$work"
git init -q --bare "$work/origin.git"
cp -r "$root/pruebas/demo-api" "$work/repo"

envs="$work/repo/infra/terraform/envs/dev"
mkdir -p "$envs"
tr -d '\r' <"$root/pruebas/aws/pipeline/main.tf" >"$envs/main.tf"
cat >"$envs/backend.tf" <<EOF
terraform {
  backend "s3" {
    bucket       = "$bucket"
    key          = "pipeline.tfstate"
    region       = "$region"
    use_lockfile = true
  }
}
EOF

cat >"$work/repo/.vali-pipeline/spec.json" <<EOF
{
  "schemaVersion": 1,
  "name": "vali-demo-api",
  "tools": { "node": "24" },
  "triggers": [{ "event": "push", "branches": ["main"] }],
  "images": [{ "name": "api", "platform": "linux/amd64" }],
  "secrets": [{ "name": "SMOKE_TOKEN", "source": { "kind": "aws-secrets-manager", "id": "vali-demo/smoke" } }],
  "infra": {
    "source": "existing", "root": "infra/terraform", "dir": "infra/terraform/envs/{environment}",
    "state": { "kind": "s3", "lock": "lockfile" }
  },
  "environments": [{
    "name": "dev", "branch": "main", "deployEnabled": true,
    "variables": { "SMOKE_URL": "$url" },
    "identity": { "kind": "aws", "accountId": "$account", "region": "$region",
                  "planRole": "ci-plan", "deployRole": "ci-deploy", "localProfile": "$profile" },
    "registry": { "kind": "ecr", "repository": "vali-demo-api" },
    "target": { "kind": "aws-ecs", "cluster": "vali-demo", "service": "vali-demo-api" }
  }],
  "stages": [
    { "name": "calidad", "steps": [{ "action": "InstallDependencies" }, { "run": "npm test" }] },
    { "name": "terraform", "steps": [{ "action": "TerraformValidate" }] },
    { "name": "publicar", "access": "deploy", "docker": true, "dependsOn": ["calidad", "terraform"], "steps": [
      { "action": "BuildImage", "params": { "image": "api" } },
      { "action": "ScanImage", "params": { "image": "api" } },
      { "action": "PublishImage", "params": { "image": "api" } }
    ] },
    { "name": "plan", "access": "plan", "dependsOn": ["terraform"], "steps": [{ "action": "TerraformPlan" }] },
    { "name": "infra", "access": "deploy", "dependsOn": ["publicar", "plan"], "steps": [
      { "action": "TerraformApply" }
    ] },
    { "name": "desplegar", "access": "deploy", "dependsOn": ["infra"], "steps": [
      { "action": "RunMigrations", "params": { "image": "api", "command": "echo migrado" } },
      { "action": "DeployApp", "params": { "image": "api" } },
      { "action": "SmokeTest", "env": { "URL": { "var": "SMOKE_URL" } } },
      { "name": "Secreto", "run": "echo token=\$SMOKE_TOKEN", "env": { "SMOKE_TOKEN": { "secret": "SMOKE_TOKEN" } } }
    ] }
  ]
}
EOF

git -C "$work/repo" init -q -b main
git -C "$work/repo" config core.autocrlf false
git -C "$work/repo" remote add origin "$work/origin.git"
commit() {
  git -C "$work/repo" add -A
  git -C "$work/repo" commit -qm "$1"
  git -C "$work/repo" push -q origin main
}
active() {
  cloud ecs describe-services --cluster vali-demo --services vali-demo-api \
    --query 'services[0].taskDefinition' --output text
}
marker() { cloud ssm get-parameter --name "$1" --query Parameter.Name --output text 2>/dev/null || echo no-existe; }
deploy() { pipeline deploy --environment=dev --force-local --verbose 2>&1 | tee "$work/deploy.log"; }
new_version() { echo "// $1" >>"$work/repo/src/server.js"; }
# El parámetro lo crea el pipeline, así que no está en el estado de `pruebas/aws`
trap 'cloud ssm delete-parameter --name /vali-demo/marker >/dev/null 2>&1 || true' EXIT

echo "== 1. primera versión, con Terraform, migración, secreto y prueba de humo"
commit "version 1"
deploy || fail "el primer despliegue"
first=$(active)
[ "$(marker /vali-demo/marker)" = /vali-demo/marker ] || fail "Terraform no creó el parámetro"
grep -q "token=\*\*\*" "$work/deploy.log" || fail "el secreto no llegó o no se ocultó"
! grep -qF "$token" "$work/deploy.log" || fail "el secreto salió en claro"
! pipeline logs 1 | grep -qF "$token" || fail "el secreto quedó en el historial"

echo "== 2. segunda versión"
new_version "version 2"
commit "version 2"
deploy || fail "el segundo despliegue"
second=$(active)
[ "$second" != "$first" ] || fail "el segundo despliegue no cambió la revisión"

echo "== 3. una migración que falla no despliega"
new_version "version 3"
sed -i 's/"command": "echo migrado"/"command": "exit 3"/' "$work/repo/.vali-pipeline/spec.json"
commit "version 3"
! deploy || fail "desplegó con la migración fallida"
grep -q "la migración terminó con 3" "$work/deploy.log" || fail "falló por otra cosa"
[ "$(active)" = "$second" ] || fail "la migración fallida cambió la revisión"

echo "== 4. rollback a la primera versión"
pipeline rollback --environment=dev --force-local
[ "$(active)" = "$first" ] || fail "el rollback dejó $(active) y se esperaba $first"

echo "== 5. un plan que reemplaza un recurso no se aplica"
sed -i 's/"command": "exit 3"/"command": "echo migrado"/' "$work/repo/.vali-pipeline/spec.json"
sed -i 's|"/vali-demo/marker"|"/vali-demo/marker-nuevo"|' "$envs/main.tf"
commit "version 4"
! deploy || fail "aplicó un plan que reemplaza"
grep -q "borra o reemplaza" "$work/deploy.log" || fail "falló por otra cosa"
[ "$(marker /vali-demo/marker)" = /vali-demo/marker ] || fail "se borró el parámetro"
[ "$(marker /vali-demo/marker-nuevo)" = no-existe ] || fail "se creó el parámetro nuevo"
[ "$(active)" = "$first" ] || fail "cambió la revisión"

echo "Correcto: los cinco escenarios."
echo "Borra el clon $work y destruye la infraestructura cuando termines."
