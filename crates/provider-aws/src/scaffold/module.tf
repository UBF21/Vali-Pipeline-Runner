# Creado por `vali-pipeline infra`. Es tuyo: edítalo. No se vuelve a sobrescribir.
# Un servicio en ECS Fargate detrás de un balanceador, en la VPC por defecto.

terraform {
  required_version = ">= 1.10"
  required_providers {
    aws = {
      source  = "hashicorp/aws"
      version = "~> 6.0"
    }
  }
}

variable "name" { type = string }
variable "cluster" { type = string }
variable "service" { type = string }
variable "repository" { type = string }
variable "port" { type = number }
variable "health_path" { type = string }
variable "architecture" { type = string }

variable "allowed_cidrs" {
  description = "Quién llega al balanceador. Vacío: nadie"
  type        = list(string)
}

data "aws_region" "current" {}

data "aws_vpc" "default" {
  default = true
}

data "aws_subnets" "default" {
  filter {
    name   = "vpc-id"
    values = [data.aws_vpc.default.id]
  }
}

locals {
  # AWS reserva estos prefijos, y el balanceador y su grupo admiten 32 caracteres. Al recortar,
  # un resumen del nombre completo evita que dos ambientes choquen
  base       = can(regex("^(internal|sg)-", var.name)) ? "app-${var.name}" : var.name
  short_name = length(local.base) <= 32 ? local.base : "${trimsuffix(substr(local.base, 0, 23), "-")}-${substr(md5(local.base), 0, 8)}"
}

resource "aws_ecr_repository" "this" {
  name = var.repository
  # Cada commit publica su etiqueta una sola vez
  image_tag_mutability = "IMMUTABLE"

  image_scanning_configuration {
    scan_on_push = true
  }
}

resource "aws_cloudwatch_log_group" "this" {
  name              = "/ecs/${var.name}"
  retention_in_days = 30
}

resource "aws_iam_role" "execution" {
  name = "${local.short_name}-exec"
  assume_role_policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect    = "Allow"
      Action    = "sts:AssumeRole"
      Principal = { Service = "ecs-tasks.amazonaws.com" }
    }]
  })
}

resource "aws_iam_role_policy_attachment" "execution" {
  role       = aws_iam_role.execution.name
  policy_arn = "arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy"
}

resource "aws_security_group" "balancer" {
  name        = "${local.short_name}-alb"
  description = "Entrada al balanceador"
  vpc_id      = data.aws_vpc.default.id
}

# Reglas sueltas: al quitar una dirección de la lista, su regla se borra de verdad
resource "aws_vpc_security_group_ingress_rule" "balancer" {
  for_each = toset(var.allowed_cidrs)

  security_group_id = aws_security_group.balancer.id
  cidr_ipv4         = each.value
  from_port         = 80
  to_port           = 80
  ip_protocol       = "tcp"
}

resource "aws_vpc_security_group_egress_rule" "balancer" {
  security_group_id = aws_security_group.balancer.id
  cidr_ipv4         = data.aws_vpc.default.cidr_block
  from_port         = var.port
  to_port           = var.port
  ip_protocol       = "tcp"
}

resource "aws_security_group" "task" {
  name        = local.short_name
  description = "Solo entra el balanceador"
  vpc_id      = data.aws_vpc.default.id

  ingress {
    from_port       = var.port
    to_port         = var.port
    protocol        = "tcp"
    security_groups = [aws_security_group.balancer.id]
  }

  # Descargar la imagen y hablar con bases de datos u otros servicios
  #trivy:ignore:AVD-AWS-0104
  egress {
    from_port   = 0
    to_port     = 0
    protocol    = "-1"
    cidr_blocks = ["0.0.0.0/0"]
  }
}

# Es público a propósito; `allowed_cidrs` decide quién entra
#trivy:ignore:AVD-AWS-0053
resource "aws_lb" "this" {
  name               = local.short_name
  security_groups    = [aws_security_group.balancer.id]
  subnets            = data.aws_subnets.default.ids
  load_balancer_type = "application"

  drop_invalid_header_fields = true
}

resource "aws_lb_target_group" "this" {
  name                 = local.short_name
  port                 = var.port
  protocol             = "HTTP"
  target_type          = "ip"
  vpc_id               = data.aws_vpc.default.id
  deregistration_delay = 30

  health_check {
    path                = var.health_path
    interval            = 10
    healthy_threshold   = 2
    unhealthy_threshold = 3
  }
}

# PENDIENTE DE DECIDIR: HTTP sin cifrar. Con un dominio, cambia a HTTPS con un certificado de ACM
# y quita la línea siguiente.
#trivy:ignore:AVD-AWS-0054
resource "aws_lb_listener" "this" {
  load_balancer_arn = aws_lb.this.arn
  port              = 80
  protocol          = "HTTP"

  default_action {
    type             = "forward"
    target_group_arn = aws_lb_target_group.this.arn
  }
}

resource "aws_ecs_cluster" "this" {
  name = var.cluster
}

resource "aws_ecs_task_definition" "this" {
  family                   = var.name
  requires_compatibilities = ["FARGATE"]
  network_mode             = "awsvpc"
  cpu                      = 256
  memory                   = 512
  execution_role_arn       = aws_iam_role.execution.arn

  runtime_platform {
    operating_system_family = "LINUX"
    cpu_architecture        = var.architecture
  }

  container_definitions = jsonencode([{
    name = "app"
    # Todavía no existe: la primera imagen la pone el primer despliegue
    image        = "${aws_ecr_repository.this.repository_url}:bootstrap"
    essential    = true
    portMappings = [{ containerPort = var.port }]
    logConfiguration = {
      logDriver = "awslogs"
      options = {
        awslogs-group         = aws_cloudwatch_log_group.this.name
        awslogs-region        = data.aws_region.current.region
        awslogs-stream-prefix = "app"
      }
    }
  }])
}

resource "aws_ecs_service" "this" {
  name            = var.service
  cluster         = aws_ecs_cluster.this.id
  task_definition = aws_ecs_task_definition.this.arn
  desired_count   = 1
  launch_type     = "FARGATE"

  health_check_grace_period_seconds = 30

  deployment_circuit_breaker {
    enable   = true
    rollback = true
  }

  network_configuration {
    subnets          = data.aws_subnets.default.ids
    security_groups  = [aws_security_group.task.id]
    assign_public_ip = true
  }

  load_balancer {
    target_group_arn = aws_lb_target_group.this.arn
    container_name   = "app"
    container_port   = var.port
  }

  depends_on = [aws_iam_role_policy_attachment.execution, aws_lb_listener.this]

  lifecycle {
    # La revisión la cambia el pipeline
    ignore_changes = [task_definition]
  }
}

output "url" {
  value = "http://${aws_lb.this.dns_name}${var.health_path}"
}
