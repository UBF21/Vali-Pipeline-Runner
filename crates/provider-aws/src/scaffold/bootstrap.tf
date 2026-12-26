# Creado por `vali-pipeline infra`. Se aplica una sola vez por cuenta, a mano:
#   terraform init && terraform apply
# Su propio state queda en esta carpeta; guárdalo o impórtalo si la borras.

terraform {
  required_version = ">= 1.10"
  required_providers {
    aws = {
      source  = "hashicorp/aws"
      version = "~> 6.0"
    }
  }
}

provider "aws" {
  region              = "@REGION@"
  allowed_account_ids = ["@ACCOUNT@"]
}

# Cifrado con la llave de S3; una llave propia (KMS) tiene costo mensual
#trivy:ignore:AVD-AWS-0132
resource "aws_s3_bucket" "state" {
  bucket = "@BUCKET@"
}

resource "aws_s3_bucket_versioning" "state" {
  bucket = aws_s3_bucket.state.id

  versioning_configuration {
    status = "Enabled"
  }
}

resource "aws_s3_bucket_public_access_block" "state" {
  bucket                  = aws_s3_bucket.state.id
  block_public_acls       = true
  block_public_policy     = true
  ignore_public_acls      = true
  restrict_public_buckets = true
}
