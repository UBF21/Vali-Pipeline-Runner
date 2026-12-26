# Una VPS desechable para `probar-vps.sh`: Ubuntu con Docker, y un repositorio ECR que hace de
# registro privado. Las llaves se generan aquí y quedan en el estado local: solo sirven para la prueba.

terraform {
  required_version = ">= 1.10"
  required_providers {
    aws = {
      source  = "hashicorp/aws"
      version = "~> 6.0"
    }
    tls = {
      source  = "hashicorp/tls"
      version = "~> 4.0"
    }
  }
}

provider "aws" {
  region = var.region
  default_tags {
    tags = { project = "vali-demo" }
  }
}

variable "region" {
  type    = string
  default = "us-east-1"
}

variable "my_ip" {
  description = "Única IP que llega a SSH y a la aplicación"
  type        = string
}

resource "tls_private_key" "client" {
  algorithm = "ED25519"
}

resource "tls_private_key" "host" {
  algorithm = "ED25519"
}

data "aws_ssm_parameter" "ubuntu" {
  name = "/aws/service/canonical/ubuntu/server/24.04/stable/current/amd64/hvm/ebs-gp3/ami-id"
}

data "aws_vpc" "default" {
  default = true
}

resource "aws_security_group" "vps" {
  name        = "vali-demo-vps"
  description = "SSH y la app solo desde quien prueba"
  vpc_id      = data.aws_vpc.default.id

  ingress {
    from_port   = 22
    to_port     = 22
    protocol    = "tcp"
    cidr_blocks = ["${var.my_ip}/32"]
  }
  ingress {
    from_port   = 8080
    to_port     = 8080
    protocol    = "tcp"
    cidr_blocks = ["${var.my_ip}/32"]
  }
  # La salida la corta la prueba dentro del servidor, después de usarla para el caso con registro
  egress {
    from_port   = 0
    to_port     = 0
    protocol    = "-1"
    cidr_blocks = ["0.0.0.0/0"]
  }
}

resource "aws_instance" "vps" {
  ami                         = data.aws_ssm_parameter.ubuntu.insecure_value
  instance_type               = "t3.small"
  vpc_security_group_ids      = [aws_security_group.vps.id]
  associate_public_ip_address = true
  user_data_replace_on_change = true

  metadata_options {
    http_tokens = "required"
  }
  root_block_device {
    volume_size = 12
    encrypted   = true
  }

  user_data = <<-EOF
    #cloud-config
    ${yamlencode({
  ssh_keys = {
    ed25519_private = tls_private_key.host.private_key_openssh
    ed25519_public  = tls_private_key.host.public_key_openssh
  }
  ssh_authorized_keys = [tls_private_key.client.public_key_openssh]
  package_update      = true
  packages            = ["docker.io", "docker-compose-v2"]
  runcmd              = [["usermod", "-aG", "docker", "ubuntu"], ["touch", "/var/tmp/vali-listo"]]
})}
  EOF
}

resource "aws_ecr_repository" "api" {
  name         = "vali-demo-vps-api"
  force_delete = true
}

output "host" {
  value = aws_instance.vps.public_ip
}

output "fingerprint" {
  value = tls_private_key.host.public_key_fingerprint_sha256
}

output "host_public_key" {
  value = trimspace(tls_private_key.host.public_key_openssh)
}

output "private_key" {
  value     = tls_private_key.client.private_key_openssh
  sensitive = true
}

output "registry" {
  value = split("/", aws_ecr_repository.api.repository_url)[0]
}

output "repository" {
  value = aws_ecr_repository.api.name
}
