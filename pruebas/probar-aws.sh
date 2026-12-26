#!/usr/bin/env bash
# Aceptación de la etapa 0.4: despliega dos versiones de la demo y vuelve a la primera.
# Antes hay que crear la infraestructura de `pruebas/aws` con Terraform.
# Uso: AWS_PROFILE_DEMO=<perfil> CI_WORKDIR=C:/ruta bash pruebas/probar-aws.sh
set -euo pipefail

profile="${AWS_PROFILE_DEMO:?indica el perfil de AWS de pruebas en AWS_PROFILE_DEMO}"
work="${CI_WORKDIR:?indica en CI_WORKDIR dónde crear los clones}/vali-demo-aws"
region="${AWS_REGION_DEMO:-us-east-1}"
root="$(cd "$(dirname "$0")/.." && (pwd -W 2>/dev/null || pwd))"
account=$(aws sts get-caller-identity --profile "$profile" --query Account --output text)

cargo build -q --manifest-path "$root/Cargo.toml"
pipeline() { "$root/target/debug/vali-pipeline" --repo "$work/repo" "$@"; }

if [ -e "$work" ]; then
  echo "ya existe $work: bórralo antes de repetir la prueba" >&2
  exit 1
fi
mkdir -p "$work"
git init -q --bare "$work/origin.git"
cp -r "$root/pruebas/demo-api" "$work/repo"
rm "$work/repo/.vali-pipeline/spec.json"
cat >"$work/repo/.vali-pipeline/spec.json" <<EOF
{
  "schemaVersion": 1,
  "name": "vali-demo-api",
  "tools": { "node": "24" },
  "triggers": [{ "event": "push", "branches": ["main"] }],
  "images": [{ "name": "api", "platform": "linux/amd64" }],
  "environments": [{
    "name": "dev", "branch": "main", "deployEnabled": true,
    "identity": { "kind": "aws", "accountId": "$account", "region": "$region",
                  "planRole": "ci-plan", "deployRole": "ci-deploy", "localProfile": "$profile" },
    "registry": { "kind": "ecr", "repository": "vali-demo-api" },
    "target": { "kind": "aws-ecs", "cluster": "vali-demo", "service": "vali-demo-api" }
  }],
  "stages": [
    { "name": "calidad", "steps": [{ "action": "InstallDependencies" }, { "run": "npm test" }] },
    { "name": "publicar", "access": "deploy", "docker": true, "dependsOn": ["calidad"], "steps": [
      { "action": "BuildImage", "params": { "image": "api" } },
      { "action": "ScanImage", "params": { "image": "api" } },
      { "action": "PublishImage", "params": { "image": "api" } }
    ] },
    { "name": "desplegar", "access": "deploy", "dependsOn": ["publicar"], "steps": [
      { "action": "DeployApp", "params": { "image": "api" } }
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
  aws ecs describe-services --profile "$profile" --region "$region" --cluster vali-demo \
    --services vali-demo-api --query 'services[0].taskDefinition' --output text
}

commit "version 1"
pipeline deploy --environment=dev --force-local
first=$(active)

echo "// version 2" >>"$work/repo/src/server.js"
commit "version 2"
pipeline deploy --environment=dev --force-local
second=$(active)
[ "$second" != "$first" ] || { echo "el segundo despliegue no cambió la revisión" >&2; exit 1; }

pipeline rollback --environment=dev --force-local
back=$(active)
[ "$back" = "$first" ] || { echo "el rollback dejó $back y se esperaba $first" >&2; exit 1; }

echo "Correcto: desplegadas dos versiones y recuperada la primera."
echo "Borra el clon $work y destruye la infraestructura cuando termines."
