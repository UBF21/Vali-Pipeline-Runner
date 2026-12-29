# Vali-Pipeline-Runner

CI/CD que corre en tu máquina. Describes el pipeline una vez en `.vali-pipeline/spec.json`, lo ejecutas en local
con Docker y, del mismo spec, generas los workflows de GitHub Actions o GitLab CI.

- CLI `vali-pipeline` (Rust), para Windows y Linux.
- Aplicación de escritorio (Tauri, React): la corrida como mapa de metro, historial y ambientes.
- Despliegue y vuelta atrás en AWS ECS o en un VPS por SSH.

## Compilar

Necesitas Rust estable, Docker, git y Node 24.

```bash
cargo build --release -p vali-pipeline-runner        # la CLI

cd crates/gui/ui && npm ci && npm run build && cd -  # la interfaz
cargo build --release -p vali-pipeline-gui           # la aplicación
```

La aplicación ejecuta la CLI que tenga al lado, así que compila las dos.

## Usar

```bash
vali-pipeline init      # propone un spec para el repo
vali-pipeline run       # lo corre con Docker
vali-pipeline generate  # escribe el workflow de tu proveedor
vali-pipeline history
```

## Probar

```bash
cargo test
cargo test -- --ignored      # las que necesitan Docker
npm --prefix crates/gui/ui test
bash pruebas/probar-demo.sh  # de punta a punta, con el proyecto de ejemplo
```

El plano del proyecto está en [docs/PLANO.md](docs/PLANO.md) y el diseño aprobado en [docs/diseno](docs/diseno).

Licencia MIT.
