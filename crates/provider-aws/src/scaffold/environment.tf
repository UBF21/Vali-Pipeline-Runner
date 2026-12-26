# Creado por `vali-pipeline infra`. Es tuyo: edítalo. No se vuelve a sobrescribir.
# Antes del primer despliegue, a mano: `vali-bootstrap` (el bucket del state) y después esta carpeta,
# porque el repositorio ECR tiene que existir para publicar la imagen.

terraform {
  required_version = ">= 1.10"

  backend "s3" {
    bucket       = "@BUCKET@"
    key          = "@KEY@"
    region       = "@STATE_REGION@"
    use_lockfile = true
  }

  required_providers {
    aws = {
      source  = "hashicorp/aws"
      version = "~> 6.0"
    }
  }
}

provider "aws" {
  region = "@REGION@"
  # Con las credenciales de otra cuenta no hace nada
  allowed_account_ids = ["@ACCOUNT@"]

  default_tags {
    tags = { project = "@PROJECT@", environment = "@ENVIRONMENT@" }
  }
}

module "service" {
  source = "@MODULE@"

  name          = "@NAME@"
  cluster       = "@CLUSTER@"
  service       = "@SERVICE@"
  repository    = "@REPOSITORY@"
  port          = @PORT@
  health_path   = "@HEALTH@"
  architecture  = "@ARCHITECTURE@"
  allowed_cidrs = @CIDRS@
}

output "url" {
  value = module.service.url
}
