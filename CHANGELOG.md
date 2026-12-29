# Cambios

## [0.1.0] - sin publicar

- CLI `vali-pipeline`: corre en local, con Docker, el pipeline descrito en `.vali-pipeline/spec.json`.
- Genera los workflows de GitHub Actions y GitLab CI a partir del mismo spec, y el Terraform inicial de AWS.
- Despliegue y vuelta atrás en AWS ECS y en un VPS por SSH, con y sin salida a internet.
- Aplicación de escritorio: corrida en vivo como mapa de metro, historial y ambientes.
