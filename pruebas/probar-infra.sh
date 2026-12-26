#!/usr/bin/env bash
# El Terraform que escribe `vali-pipeline infra` debe pasar el propio pipeline y planificar contra AWS.
# Uso: pruebas/probar-infra.sh
#      AWS_PROFILE_DEMO=dev AWS_ACCOUNT_DEMO=<cuenta> pruebas/probar-infra.sh   (añade un `plan`, que no crea nada)
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
base="${CI_WORKDIR:-${TMPDIR:-/tmp}}"
work="$base/vali-infra-$$"
trap 'find "$work" -delete 2>/dev/null || true' EXIT
account="${AWS_ACCOUNT_DEMO:-111111111111}"

cargo build --quiet --release --manifest-path "$root/Cargo.toml"
bin="$root/target/release/vali-pipeline"

mkdir -p "$work/.vali-pipeline"
cp -r "$root/pruebas/demo-api/Dockerfile" "$root/pruebas/demo-api/package.json" "$work/"
cat >"$work/.vali-pipeline/spec.json" <<EOF
{ "schemaVersion": 1, "name": "vali-demo-gen", "tools": { "terraform": "1.16.6" },
  "triggers": [{ "event": "pullRequest", "branches": ["main"] }, { "event": "push", "branches": ["main"] }],
  "images": [{ "name": "api", "context": ".", "dockerfile": "Dockerfile", "platform": "linux/amd64" }],
  "environments": [{ "name": "dev", "branch": "main", "protected": false, "deployEnabled": true,
    "identity": { "kind": "aws", "accountId": "$account", "region": "us-east-1",
      "planRole": "ci-plan", "deployRole": "ci-deploy", "localProfile": "${AWS_PROFILE_DEMO:-dev}" },
    "registry": { "kind": "ecr", "repository": "vali-demo-gen" },
    "target": { "kind": "aws-ecs", "cluster": "vali-demo-gen", "service": "vali-demo-gen-api" } }],
  "infra": { "source": "existing", "root": "infra/terraform", "dir": "infra/terraform/envs/{environment}",
    "state": { "kind": "s3", "lock": "lockfile" } },
  "stages": [{ "name": "terraform", "steps": [{ "action": "TerraformValidate" }] }] }
EOF
MSYS_NO_PATHCONV=1 "$bin" infra --repo "$work" --port 3000 --health-path /health --allow-cidr 203.0.113.7/32

git -C "$work" init -q -b main
git -C "$work" config core.autocrlf false
git -C "$work" add -A
git -C "$work" -c user.name=demo -c user.email=demo@example.com commit -qm "demo"

echo "== El pipeline valida lo generado"
"$bin" run --repo "$work"

echo "== Análisis de seguridad de la configuración"
mount="$(cd "$work" && { pwd -W 2>/dev/null || pwd; })"
MSYS_NO_PATHCONV=1 docker run --rm -v "$mount/infra:/infra:ro" aquasec/trivy:0.77.0 config --exit-code 1 \
  --severity CRITICAL,HIGH /infra

[ -n "${AWS_PROFILE_DEMO:-}" ] || { echo "OK (sin plan contra AWS)"; exit 0; }

echo "== Plan contra AWS, sin state remoto y sin aplicar"
for folder in "$work/infra/terraform/envs/dev" "$work/infra/terraform/vali-bootstrap/dev"; do
  sed -i '/backend "s3" {/,/^  }/d' "$folder/main.tf"
  AWS_PROFILE="$AWS_PROFILE_DEMO" terraform -chdir="$folder" init -input=false -no-color >/dev/null
  AWS_PROFILE="$AWS_PROFILE_DEMO" terraform -chdir="$folder" plan -input=false -no-color | grep -E "will be|^Plan:|Error"
done
echo "OK"
