# La infraestructura que aplica el propio pipeline durante la prueba: lo más barato que existe.
# `probar-aws.sh` la copia al repo de prueba y le añade el backend.

terraform {
  required_version = ">= 1.10"
  required_providers {
    aws = {
      source  = "hashicorp/aws"
      version = "~> 6.0"
    }
  }
}

provider "aws" {}

resource "aws_ssm_parameter" "marker" {
  name  = "/vali-demo/marker"
  type  = "String"
  value = "creado-por-el-pipeline"
}
