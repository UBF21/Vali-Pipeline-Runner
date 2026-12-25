# Plantillas de comprobaciones recomendadas

`init` revisa el repo y propone estas plantillas. Tres reglas:

1. **Sin evidencia, no se añade.** Si no hay tests, no se crea un paso de tests: uno vacío saldría en verde y daría una seguridad falsa.
2. **Lo omitido se informa.** Ejemplo: "Tests: no encontré ninguno, no se añadió".
3. **El usuario confirma.** La plantilla se copia al spec como pasos normales, visibles y editables.

## 1. Universales: no dependen del stack

| Plantilla | Herramienta | Se añade si | Propuesta |
|---|---|---|---|
| Secretos en código e historial | Gitleaks | Siempre | Activada |
| Análisis estático de seguridad | Semgrep | Hay código en un lenguaje soportado | Activada |
| Dependencias vulnerables | OSV-Scanner | Hay un lockfile | Activada |

Semgrep elige las reglas según el lenguaje, pero la plantilla es la misma.

## 2. Según los archivos: tampoco dependen del lenguaje

| Plantilla | Herramienta | Se añade si | Propuesta |
|---|---|---|---|
| Buenas prácticas del Dockerfile | Hadolint | Hay `Dockerfile` | Activada |
| Construir y escanear la imagen | Docker y Trivy | Hay `Dockerfile` | Activada |
| Formato y validez de Terraform | Terraform | Hay `*.tf` | Activada |
| Configuración insegura de infraestructura | Trivy `config` | Hay `*.tf` | Activada |
| Scripts de shell | ShellCheck | Hay `*.sh` | Activada |
| Workflows de GitHub | actionlint | Hay `.github/workflows` | Activada |

## 3. Según el proyecto: solo si ya lo tiene

| Plantilla | Evidencia en Node | Evidencia en .NET |
|---|---|---|
| Formato | Script `format:check` o Prettier/Biome configurado | `.editorconfig` |
| Lint | Script `lint` o ESLint/Biome configurado | Analizadores activos |
| Tipos | Script `typecheck` o `tsconfig.json` | Incluido en el build |
| Tests | Script `test` real y al menos un archivo de test | Proyecto con `Microsoft.NET.Test.Sdk` |
| Cobertura mínima | Umbral ya configurado | Umbral ya configurado |
| Build | Script `build` | `*.sln` o `*.csproj` |
| Integración | Script `test:int` o similar | Proyecto de tests de integración |
| E2E | Playwright o Cypress configurado | Igual |

El script que crea `npm init` ("no test specified") cuenta como **sin tests**.
Integración pregunta qué servicios necesita, por ejemplo Postgres.

## 4. Opcionales: se ofrecen, no se activan

| Plantilla | Herramienta | Cuándo conviene |
|---|---|---|
| Inventario de componentes (SBOM) | Syft | Clientes o auditorías que lo piden |
| Licencias de dependencias | Trivy | Software que se distribuye |
| Firma de la imagen | Cosign | El destino verifica firmas |
| Escaneo de la aplicación desplegada | OWASP ZAP | API o web pública; solo fuera de producción |
| La cobertura no baja respecto a la rama base | Propia | Equipos con cobertura estable |

Actualizar dependencias (Renovate o Dependabot) no es un paso del pipeline; `init` solo lo sugiere si falta.

## 5. Bloquear o solo informar

Un proyecto existente puede tener fallos previos. `init` ejecuta cada plantilla una vez:

- si pasa, queda en `mode: "block"`;
- si falla, muestra los hallazgos y ofrece `mode: "report"`, que avisa sin detener el pipeline.

Gitleaks siempre queda en `block`: un secreto expuesto hay que rotarlo, no posponerlo. Los falsos positivos se excluyen uno a uno.

Hadolint, ShellCheck y actionlint solo fallan desde nivel `warning`: los avisos informativos no detienen nada.

## 6. Agrupación en stages

Un stage por herramienta sería más lento, y GitHub redondea cada job al minuto en repos privados. Por eso:

| Stage | Contenido |
|---|---|
| `secretos` | Gitleaks. Va aparte porque nunca pasa a `report` |
| `revision-estatica` | OSV-Scanner, Hadolint, ShellCheck, actionlint y Trivy `config` |
| `sast` | Semgrep, con su propia imagen |
| `calidad` | Formato, lint, tipos, tests y build |
| `integracion` | Tests con servicios |
| `terraform`, `imagen` | Solo si aplican |

`revision-estatica` usa `failFast: false`: ejecuta todas las revisiones y muestra todos los fallos juntos.

## 7. Mantenimiento

- Cada stage guarda su origen y versión: `"template": "revision-estatica@1"`.
- `templates list` muestra las disponibles y `templates add <nombre>` añade una.
- `doctor` avisa si hay una versión más nueva o si el repo ganó algo sin cubrir, como un `Dockerfile` nuevo. Nunca cambia el spec solo.
- Las versiones de las herramientas quedan fijadas en el spec.

**Probado:** Bun, pnpm, .NET, Gitleaks, OSV-Scanner, Hadolint, ShellCheck, actionlint, Trivy, Syft y Terraform se instalan con `mise` en Ubuntu 24.04, entre 3 y 27 s cada una la primera vez. Node 26 necesita además `libatomic1` en la imagen base.
