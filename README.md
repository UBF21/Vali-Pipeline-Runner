# Vali-Pipeline-Runner

**Tu pipeline de CI/CD, en tu máquina.** Lo describes una vez en `.vali-pipeline/spec.json`, lo corres con Docker
antes de hacer push y, del mismo archivo, generas los workflows de GitHub Actions o GitLab CI.

Sirve cuando quieres saber si el CI va a pasar sin esperar la cola, cuando los minutos de tu proveedor se acabaron
o cuando necesitas desplegar sin depender de él.

## Qué puedes hacer

| Quiero… | Comando |
|---|---|
| Empezar en un repo sin pipeline | `vali-pipeline init` |
| Ver si la máquina y el repo están listos | `vali-pipeline doctor` |
| Comprobar el spec sin ejecutar nada | `vali-pipeline validate` |
| Correr el CI de mi commit | `vali-pipeline run` |
| Probar también lo que no he confirmado | `vali-pipeline run --dirty` |
| Reanudar desde un stage | `vali-pipeline run --from <stage>` |
| Correr un PR y dejar el resultado en el commit | `vali-pipeline run --pr <n>` |
| Ver corridas anteriores y su salida | `vali-pipeline history`, `vali-pipeline logs <n>` |
| Generar el pipeline de la nube | `vali-pipeline generate --provider github` (o `gitlab`) |
| Comprobar que el generado está al día | `vali-pipeline generate --check` |
| Añadir comprobaciones ya hechas | `vali-pipeline templates list`, `templates add <nombre>` |
| Crear el Terraform inicial de AWS | `vali-pipeline infra` |
| Desplegar | `vali-pipeline deploy --environment dev` |
| Volver a la versión anterior | `vali-pipeline rollback --environment dev` |
| Limpiar restos de corridas cortadas | `vali-pipeline clean` |

Todos aceptan `--repo <carpeta>`; `vali-pipeline <comando> --help` enseña el resto.

## La aplicación de escritorio

Lo mismo, a la vista:

- **Pipeline:** la corrida como un mapa de metro que se calcula de las dependencias del spec, con la salida de cada
  stage en vivo, lo que suele tardar y botón de cancelar.
- **Historial:** gráfica de corridas, recorrido con el camino crítico, comparación con la anterior, archivos del
  commit y hasta qué ambiente llegó.
- **Ambientes:** qué hay desplegado en cada uno, qué commits esperan, desplegar y volver atrás con confirmación.

```bash
vali-pipeline-gui ruta/al/repo
```

## Instalar

Todavía no hay versión publicada: se compila desde el código. Necesitas Rust estable, Docker, git y, para la
aplicación, Node 24.

```bash
git clone https://github.com/UBF21/Vali-Pipeline-Runner.git
cd Vali-Pipeline-Runner

cargo install --path crates/cli                         # la CLI: vali-pipeline

(cd crates/gui/ui && npm ci && npm run build)           # la interfaz
cargo build --release -p vali-pipeline-gui -p vali-pipeline-runner
```

La aplicación ejecuta la CLI que tenga al lado (`target/release`).

## Primer uso

```bash
cd tu-proyecto
vali-pipeline init        # mira el repo y propone comprobaciones
git add .vali-pipeline && git commit -m "ci: añade el spec"
vali-pipeline run
```

## Un spec pequeño

```json
{
  "schemaVersion": 1,
  "name": "mi-api",
  "tools": { "node": "24" },
  "triggers": [{ "event": "pullRequest", "branches": ["main"] }],
  "stages": [
    { "name": "calidad", "steps": [{ "action": "InstallDependencies" }, { "run": "npm test" }] },
    { "name": "extra", "dependsOn": ["calidad"], "steps": [{ "run": "npm run build" }] }
  ]
}
```

Los stages pueden levantar servicios (una base de datos, por ejemplo), pasarse archivos, limitar su tiempo o solo
informar sin detener. Hay ejemplos completos con despliegue en [docs/ejemplos](docs/ejemplos).

## Qué está probado

| | Estado |
|---|---|
| Correr en local con Docker | Probado |
| Despliegue y rollback en AWS ECS | Probado contra una cuenta real |
| Despliegue en VPS por SSH, con y sin internet | Probado; el acceso por VPN no |
| GitLab CI generado | Probado con `gitlab-ci-local`, no en gitlab.com |
| Workflows de GitHub generados | Sin comparar todavía en GitHub |
| Terraform generado | Validado y con `plan`; sin aplicar |
| Azure y Bitbucket | No soportados |

## Contribuir

`main` solo acepta cambios por Pull Request con las comprobaciones en verde.

```bash
cargo test
cargo test -- --ignored                 # las que necesitan Docker
npm --prefix crates/gui/ui test
bash pruebas/probar-demo.sh             # de punta a punta, con el proyecto de ejemplo
```

El plano del proyecto está en [docs/PLANO.md](docs/PLANO.md) y el diseño de la aplicación en
[docs/diseno](docs/diseno).

Licencia MIT.
