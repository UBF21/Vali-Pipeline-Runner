# Vali-Pipeline-Runner: plano del proyecto

Estado: aprobado, 25 dic 2026. Donde contradiga a `alcance-original/`, manda este documento.
El porqué de cada decisión está en `adr/` y las comprobaciones recomendadas, en `PLANTILLAS.md`. Los specs de `ejemplos/` usan exactamente el modelo de la sección 3.

## 1. Qué se construye

Una CLI en Rust (`vali-pipeline`) que lee `.vali-pipeline/spec.json` y con ese único archivo:

1. ejecuta el pipeline en la máquina con Docker;
2. genera el pipeline nativo del proveedor de CI (GitHub primero);
3. despliega en AWS, en una VPS o en Azure con las mismas acciones.

**Primer caso de uso:** respaldo de CI con AWS. Se valida con el proyecto ficticio `pruebas/demo-api`.
**Fuera de alcance:** SaaS, RBAC propio, Kubernetes, detección de drift.

## 2. Cómo se garantiza que local y nube hagan lo mismo

El spec no se traduce dos veces. Se compila una vez a un plan común:

```
spec.json -> validar -> ExecutionPlan -> motor Docker (lo ejecuta)
                                      -> dialecto GitHub (lo escribe como YAML)
```

- Cada acción se compila a **un script POSIX `sh`**. El motor y la nube ejecutan ese mismo script.
- Los scripts se guardan en `.vali-pipeline/generated/`, así que la nube no necesita instalar la herramienta.
- Un dialecto solo puede usar algo nativo en cuatro casos: obtener el código, instalar herramientas, caché y login en la nube.
- `generate --check` falla si los archivos generados no corresponden al spec.

La paridad cubre el resultado de cada stage, no la velocidad ni el software preinstalado en los runners de GitHub. Si un comando necesita una herramienta, se declara en `tools`.

## 3. Modelo del spec (`schemaVersion: 1`)

### Raíz

| Campo | Contenido |
|---|---|
| `name`, `schemaVersion` | Identidad y versión del formato |
| `policy` | `providerVariable` (interruptor), `statusContext`, `allowForks` |
| `tools` | Herramientas y versión, heredadas por los stages: `{ "node": "24" }` |
| `triggers[]` | `event` (`pullRequest`, `push`, `manual`) y `branches` |
| `images[]` | `name`, `context`, `dockerfile`, `platform` |
| `secrets[]` | `name`, `source`; nunca el valor |
| `environments[]` | Ver más abajo |
| `infra` | Terraform existente: `source`, `root`, `dir`, `state` |
| `stages[]` | Ver más abajo |

`tag` y `schedule` se añaden después; el validador los rechaza hasta entonces.

### Stage

| Campo | Contenido |
|---|---|
| `name`, `dependsOn[]` | Nodo y aristas del DAG |
| `when[]` | Eventos en que corre; sin definir, todos |
| `access` | `none` (por defecto), `plan` (solo lectura) o `deploy` |
| `runner` | `any` (por defecto) o `local` |
| `tools` | Herramientas propias; se suman a las de la raíz |
| `image` | Imagen propia; sustituye a `tools` |
| `template` | Plantilla y versión de origen, informativo |
| `mode` | `block` (por defecto) o `report`: avisa sin detener |
| `failFast` | `true` por defecto; con `false` ejecuta todos los pasos y falla al final |
| `history` | `shallow` (por defecto) o `full` |
| `services[]` | Contenedores auxiliares, como Postgres |
| `produces[]`, `consumes[]` | Artefactos con nombre y ruta |
| `docker` | `true` si necesita el daemon |
| `timeoutSeconds` | 1800 por defecto |
| `steps[]` | `run` (comando) o `action` (catálogo), con `env` |

El código limpio del commit está siempre presente: no existe la acción `Checkout`, así que no se puede olvidar.
Los valores de `env` son `{ "value": … }`, `{ "var": … }` o `{ "secret": … }`. Así se valida que todo secreto usado esté declarado.

### Environment

Une una rama con cuatro piezas intercambiables. Esto es lo que hace compatibles las tres plataformas:

| Pieza | AWS | VPS | Azure |
|---|---|---|---|
| `identity` | `aws` (OIDC en la nube, perfil en local) | `ssh` (llave) | `azure` (OIDC en la nube, sesión `az` en local) |
| `registry` | `ecr` | `ssh-transfer` o `private` | `acr` |
| `target` | `aws-ecs` | `ssh-compose` | `azure-container-app` |
| Secretos | Secrets Manager | Archivo local | Key Vault |
| State de Terraform | S3 con `use_lockfile` | No aplica | `azurerm` |

También lleva `branch`, `protected`, `deployEnabled` y `variables`.
Futuro ya previsto: `aws-static-site` (S3 + CloudFront), para frontends estáticos.

### Catálogo de acciones

| Acción | Acceso | Qué hace |
|---|---|---|
| `InstallDependencies` | none | Según el lockfile |
| `BuildImage`, `ScanImage` | none | Construye y escanea con Trivy |
| `PublishImage` | deploy | Publica `sha-<commit>`; si ya existe, no repite |
| `TerraformValidate` | none | `fmt` y `validate`, sin backend |
| `TerraformPlan` | plan | Plan; en un PR se comenta |
| `TerraformApply` | deploy | Plan, guardia y apply del mismo plan |
| `RunMigrations` | deploy | Tarea previa al despliegue |
| `DeployApp` | deploy | Activa la imagen en el `target` |
| `SmokeTest` | deploy | Llama a la URL pública |

Compilar, testear y revisar código van con `run`: cada proyecto ya tiene sus comandos. `init` propone esos pasos desde las plantillas.

## 4. Motor local

1. **Preflight:** Docker, disco, credenciales y secretos necesarios.
2. **Código:** el commit viaja como `git bundle` a un volumen, junto con la rama base si es un PR. Nunca se monta la carpeta de Windows.
3. **Stages:** los que no dependen entre sí corren en paralelo, 2 a la vez por defecto. Cada uno tiene su copia del código y solo comparte artefactos declarados.
4. **Red:** el stage y sus servicios comparten espacio de red. Un servicio responde en `localhost` y por su nombre.
5. **Imagen base:** Ubuntu 24.04 con git, curl, jq, `libatomic1` (lo exige Node 26) y el cliente de Docker. El Dockerfile va dentro del binario y se construye en local. Las herramientas se instalan con `mise` en un volumen de caché.
6. **Fin:** contenedores, redes y volúmenes de la corrida se borran siempre, con éxito, fallo, timeout o Ctrl+C. `clean` recoge lo que deje un corte de luz, usando etiquetas de Docker.

`run --dirty` prueba además los cambios sin commit y los archivos nuevos (lo ignorado por git y los secretos locales no viajan). `run --from=<stage>` corre ese stage, lo que depende de él y quien produce lo que consume. Ninguno se combina con `--pr`.
La primera corrida necesita red para imágenes y dependencias; las siguientes dependen de la caché.

**Docker por stage:** con `docker: true` el stage usa un daemon propio y desechable. Lo que un paso cree muere con él y `docker run -v "$PWD:…"` monta el código.

**Cachés:** cada stage tiene las suyas, separadas por evento y nivel de acceso. Lo que escribe un PR nunca lo lee un push ni un despliegue. Ocupan más disco; `clean --cache` las borra.

**Riesgo aceptado:** el daemon del stage corre como contenedor privilegiado. No ve el Docker de la máquina, pero no es una barrera contra código hostil, por eso los PR de forks se rechazan.

### Supuestos ya probados en esta máquina (Docker 29.9.2)

| Prueba | Resultado |
|---|---|
| Commit de un repo real por bundle a un volumen | Mismo SHA, historial completo y 0 archivos CRLF |
| Postgres accesible por `localhost` y por nombre | Ambos responden |
| Daemon accesible desde dentro del stage | Funciona |
| Secreto por entorno, sin el valor en los argumentos | Funciona |
| Node, Bun, pnpm, .NET, Terraform y las herramientas de revisión con `mise` | Se instalan todas en una misma imagen |

## 5. Respaldo de CI con GitHub

- **Interruptor:** los jobs generados llevan `if: vars.CI_PROVIDER != 'local'`. En local, toda acción que escribe exige `CI_PROVIDER=local` o `--force-local`.
- **Estado del PR:** `run --pr <n>` prueba el commit cabeza del PR y publica `ci-ok (local)`.
- **Protección de rama:** GitHub cuenta como correcto un job omitido por `if`. En modo local hay que exigir `ci-ok (local)`, no `ci-ok`; si no, un PR podría pasar sin CI. `doctor` lo comprueba.
- **Spec y workflow:** si no corresponden, `run --pr` se niega. En modo `github` nada lo impide todavía: añade `generate --check` a tus comprobaciones.
- **Forks:** hacen falta `policy.allowForks` y además `--allow-fork`.
- **Límite de confianza:** quien pueda escribir en el repo puede publicar ese estado. Es aceptable en equipos pequeños.
- **Plan de GitHub:** en un repo privado sin GitHub Pro o Team no hay protección de ramas (comprobado con la API de GitHub). El estado se ve en el PR, pero nada impide el merge.

### GitLab

`generate --provider gitlab` escribe `.gitlab-ci.yml` con los mismos scripts; sin `--provider` se rehacen los proveedores que el repo ya tiene. El interruptor es la variable de CI/CD `CI_PROVIDER`.

- Sin imagen propia, el job usa `ubuntu:24.04` con los paquetes de la imagen base y `mise`; se instalan en cada corrida (no hay caché).
- `docker: true` usa Docker-en-Docker: el runner necesita modo privilegiado.
- Un servicio responde por su nombre, no en `localhost`: si el stage lo usa por `localhost`, se rechaza (V16). `ready` no se ejecuta; GitLab solo espera a que el puerto responda.
- No hay job `ci-ok`: se exige "Pipelines must succeed" en el proyecto. `run --pr` sigue siendo solo de GitHub.
- No se replica: `ready` ni la vigilancia de servicios caídos a mitad de un stage. Con `docker: true`, lo publicado por Docker tampoco queda en `localhost` (falla en GitLab, no pasa en falso).
- **Estado (26 dic 2026):** `pruebas/probar-gitlab.sh` compara el motor local con `gitlab-ci-local` en cuatro casos y coinciden. Falta probar en un GitLab real.

## 6. Despliegue

Orden fijo: comprobaciones, publicar imagen, infraestructura, migraciones, activar, prueba de humo, registrar.

**Guardas:**
- El spec tiene que estar en git sin cambios, también para `rollback`.
- Todo stage que despliega espera a todas las comprobaciones, aunque el spec no lo diga, y se detiene en su primer fallo.
- Solo se despliega un commit igual a `origin/<rama>` del ambiente.
- Un ambiente `protected` pide escribir su nombre. Sin terminal exige `--confirm=<ambiente>`. La confirmación vale para esa corrida.
- Los stages de PR nunca reciben credenciales de despliegue: el validador lo impide.
- Un solo despliegue a la vez por ambiente.
- En GitHub, los revisores de un Environment se configuran a mano y dependen del plan. `doctor` avisa; el YAML no puede garantizarlo.

**Rollback:** `rollback --environment=<e>` reactiva la imagen anterior sin reconstruir. No revierte migraciones, que deben ser compatibles con la versión previa. En ECS cada revisión lleva `vali:previous` (la última que funcionó) y, al completarse, `vali:healthy`; así no depende del historial de una máquina. Si el último despliegue no se completó y el servicio ya está en la versión de antes, `rollback` se niega.

**Límites conocidos:** cancelar o agotar el tiempo no deshace lo ya enviado a AWS (un despliegue en ECS sigue; un `apply` cortado puede dejar el state bloqueado). El candado y la comprobación de `origin` son de una máquina y del inicio de la corrida: dos personas desplegando a la vez pueden dejar el commit más antiguo.

**Estado de la 0.4:** `deploy` y `rollback` funcionan desde local para AWS. Probados el 25 dic 2026 contra una cuenta de pruebas (`pruebas/probar-aws.sh`): despliegue con `TerraformPlan`, `TerraformApply`, `RunMigrations`, `SmokeTest` y un secreto de Secrets Manager sin aparecer en la salida ni en el historial; segunda versión; una migración fallida no despliega; `rollback` a la primera; un plan que reemplaza se rechaza. Falta generar en GitHub los stages con acceso (OIDC); hasta entonces el workflow los omite.

| Destino | Activación | Rollback |
|---|---|---|
| `aws-ecs` | Nueva revisión de la task definition y espera de estabilidad | Revisión anterior |
| `ssh-compose` | `docker compose up -d` con `IMAGE_TAG` | Tag anterior, retenido en la VPS |
| `azure-container-app` | Nueva revisión | Revisión anterior |

**Azure:** la sesión de `az` de Windows está cifrada y no entra al contenedor. La máquina pide dos tokens temporales (Resource Manager y ACR) y los scripts llaman a la API con `curl`; no instalan `az`. La etiqueta `vali-previous` de la aplicación guarda la última imagen que funcionó y `vali-failed` la que no arrancó: la versión mala se revierte sola y `rollback` se niega hasta el siguiente despliegue bueno. `RunMigrations` arranca el job de `target.migrationJob`, que conserva sus variables. El contenedor tiene que usar ya el repositorio ACR del ambiente. Terraform contra Azure no corre en local todavía. Terraform propio de la app puede quitar esas etiquetas al aplicar. Solo se admite el modo de revisiones `Single`. El token de Resource Manager no se renueva dentro del contenedor: si caduca a mitad, el despliegue se detiene sin revertir y lo dice. Un job que monta volúmenes no se puede usar para migrar.

**Estado de la 0.6:** `pruebas/probar-azure.sh` prueba despliegue, rollback y migración contra un Resource Manager **falso**, y los comandos de `az` se interpretan en la CLI 2.94.1. Nada se ha ejecutado contra Azure.

**VPS sin internet:** la imagen se guarda con `docker save`, se comprime y entra por SSH a `docker load`. El compose debe usar `image: <imagen>:${IMAGE_TAG}` y se comprueba en el servidor antes de activar. Se retienen `keepVersions` versiones (2 como mínimo), cada una con su compose, en `<remotePath>/.vali/`. Se verifica siempre la huella ed25519 del host. Si la versión nueva no arranca, se vuelve sola a la anterior, y `rollback` se niega hasta el siguiente despliegue bueno. Si el cambio se cortó a mitad, `rollback` reactiva la última que funcionó. La etiqueta lleva el ambiente (`dev-sha-…`) y el servidor admite un despliegue a la vez (`flock`). `rollback` no descarga imágenes: usa las retenidas. Si requiere VPN, el stage es `runner: local` y no se genera para la nube.

## 7. Terraform

- Primero se orquesta el Terraform **que ya existe**. Generar módulos es una etapa posterior.
- El state remoto es obligatorio para `apply`; con state local el validador lo rechaza.
- Se aplica el mismo archivo de plan revisado, y cualquier destrucción o reemplazo se bloquea.
- La identidad de `plan` y la de `deploy` son distintas.

**Repo sin Terraform:** `vali-pipeline infra` escribe, a partir de los ambientes `aws-ecs` del spec, un módulo (ECR, ECS Fargate, balanceador, en la VPC por defecto), una carpeta por ambiente y el bucket del state de cada cuenta (`vali-bootstrap`, se aplica una vez a mano). El puerto sale del `EXPOSE` del Dockerfile o de `--port`. Nunca escribe donde ya hay `.tf`. Sin `--allow-cidr` nadie entra al balanceador. Es HTTP: HTTPS necesita un dominio. Cada excepción al escaneo de Trivy va comentada en el archivo.

**Estado (26 dic 2026):** `pruebas/probar-infra.sh` valida lo generado con el propio pipeline, lo escanea y lo planifica contra AWS. Antes del primer despliegue se aplican a mano `vali-bootstrap` y cada ambiente (ECR tiene que existir para publicar). Falta aplicarlo y desplegar sobre él.

## 8. Secretos

| Origen | En local | En la nube |
|---|---|---|
| `native` | `.vali-pipeline/secrets.<ambiente>.local.env` | GitHub Secrets |
| `aws-secrets-manager` | Se lee con la identidad del ambiente | Igual, por OIDC |
| `azure-key-vault` | Igual | Igual |

- El archivo local se crea fuera de git y con permisos solo del usuario (`600`, o ACL en Windows).
- Los valores entran por entorno, nunca en argumentos, y se ocultan en la salida y en el historial.
- Un secreto ausente detiene la corrida antes de empezar.

## 9. Validación

| Id | Regla | Nivel |
|---|---|---|
| V01 | Nombres únicos de stages, environments, imágenes y secretos | Error |
| V02 | `dependsOn` existe y no forma ciclos | Error |
| V03 | Una dependencia corre en todos los eventos del stage que la necesita | Error |
| V04 | Todo secreto usado está declarado | Error |
| V05 | Secreto declarado y sin usar | Aviso |
| V06 | Toda variable usada existe en todos los environments aplicables | Error |
| V07 | Cada rama pertenece a un solo environment y está en el trigger `push` | Error |
| V08 | La acción tiene el `access` que necesita | Error |
| V09 | Un stage que corre en `pullRequest` no tiene `access: deploy` | Error |
| V10 | `identity`, `registry` y `target` son compatibles | Error |
| V11 | `requiresVpn` exige `runner: local` en los stages `deploy` | Error |
| V12 | Lo consumido lo produce una dependencia | Error |
| V14 | `TerraformApply` con state local | Error |
| V15 | Acción de imagen sin `docker: true` o con una imagen inexistente | Error |
| V16 | El dialecto no soporta algo del spec | Error si cambia el resultado; si no, aviso |
| V17 | `mode: report` en un stage con `access` distinto de `none` | Error |
| V18 | Un paso lleva `run` o `action`, exactamente uno | Error |
| V19 | Nombres simples, rutas relativas dentro del repo y herramientas con nombre válido | Error |

## 10. Código

```
crates/
  core/               spec, validación, plan, puertos y casos de uso
  execution-docker/   motor
  dialect-common/     scripts, YAML y selección de stages
  dialect-github/
  dialect-gitlab/
  provider-aws/       identidad, ECR, ECS, Secrets Manager
  provider-ssh/       transferencia y compose
  provider-azure/     identidad, ACR, Container Apps, Key Vault
  history-sqlite/     Diesel, con SQLite incluido
  cli/
  app/                casos de uso que la GUI comparte con la CLI
  gui/                ventana Tauri; fuera de `default-members`
```

`core` no depende de ningún otro crate. Puertos: `PipelineDialect`, `ExecutionEngine`, `CloudIdentity`, `ImageRegistry`, `Deployer`, `SecretsProvider`, `RepoProvider`, `RunStore`.
Añadir una plataforma es añadir un crate; si obliga a tocar el motor, el diseño falló.

**Comandos:** `init`, `templates`, `validate`, `generate`, `infra`, `run`, `deploy`, `rollback`, `history`, `logs`, `doctor`, `clean`.
**Códigos de salida:** 0 correcto, 1 falló el pipeline, 2 spec o uso inválido, 3 entorno no listo, 4 bloqueado por una guarda, 130 cancelado.
**Historial:** guarda la salida tal cual; un test o un análisis que imprima un token lo deja en ese archivo local.
**Historial:** `.vali-pipeline/history.db`, fuera de git, con corridas, stages y despliegues (commit, imagen actual y anterior).

## 11. Etapas

Cada una se cierra al cumplir su criterio, no por fecha.

| Etapa | Contenido | Criterio de salida |
|---|---|---|
| 0.1 | Spec, validación, plan, motor, `run`, `doctor`, `clean` | `pruebas/demo-api` sale en verde, y en rojo con un fallo provocado |
| 0.2 | GitHub, estado del PR, interruptor | Un repo de prueba da igual resultado en local y en GitHub, en verde y en rojo |
| 0.3 | `init` con detección de Node y .NET, plantillas, historial, caché | Un repo nuevo de cada tipo corre sin editar el spec, y uno sin tests no recibe paso de tests |
| 0.4 | AWS: ECR, ECS, Terraform existente, rollback | Despliegue y rollback en `dev` |
| 0.5 | VPS por SSH y VPN | Despliegue y rollback en una VPS, sin salida a internet y con ella |
| 0.6 | Azure Container Apps (programado; **sin probar en Azure**: no hay suscripción) | Despliegue y rollback **sin cambiar `core` ni el motor** |
| 0.7 | GitLab (hecho, sin probar en un GitLab real); generación de módulos Terraform. Bitbucket: **fuera de alcance por ahora: no hay cuentas para probarlo** | Mismas pruebas de paridad |
| 1.0 | GUI con Tauri | Usa los mismos casos de uso que la CLI |

### Estado de la 1.0

**26 dic 2026:** primera porción. `cargo build -p vali-pipeline-gui -p vali-pipeline-runner` y `target/debug/vali-pipeline-gui [carpeta]` abren un repo, muestran stages, validación e historial, y corren el pipeline con salida en vivo y cancelación (la ventana ejecuta la CLI con `--cancel-on-stdin`; si la ventana muere, la corrida se cancela y limpia). Sin despliegue ni rollback. **La interfaz es provisional y sin estilos: el diseño visual está por decidir.**

### Prueba de la 0.5

**Estado (26 dic 2026):** `pruebas/probar-vps.sh` pasa contra un servidor local en un contenedor y contra una instancia Ubuntu real (`VPS=aws`), sin salida a internet y con registro privado (ECR). Falta comprobar el acceso por VPN desde el contenedor (`requiresVpn`).

Se levanta una instancia Linux con Docker y Compose, desechable, y se prueban los dos casos. El primero es el que hoy hace falta resolver.

| Caso | Cómo llega la imagen | Registro (`registry`) |
|---|---|---|
| Servidor sin salida a internet | Se empaqueta aquí (`docker save`), se sube por SSH, `docker load` y `docker compose up -d` | `ssh-transfer` |
| Servidor con salida a internet | Se publica en un registro y el servidor la descarga (`docker compose pull` y `up -d`) | `private` |

En los dos: desplegar dos versiones y volver a la primera. Para el caso sin internet, Docker se instala antes y luego se corta la salida de la instancia, dejando solo la entrada SSH; así se comprueba que nada intenta descargar.

## 12. Lo que falta comprobar

Ninguno bloquea la etapa 0.1.

| Punto | Se comprueba en |
|---|---|
| El workflow generado da en GitHub el mismo resultado que en local (pasa `actionlint`; falta subirlo) | Cierre de 0.2 |
| Un contenedor de Docker Desktop alcanza la VPS por la VPN | Inicio de 0.5 |
| Permisos de la llave SSH al entrar al contenedor desde Windows | Inicio de 0.5 |
| Que Azure real acepte las peticiones: estados de una ejecución de job, fusión de etiquetas en el PATCH | Cierre de 0.6 |

## 13. Pruebas

- **Validación:** un test por regla, con un spec que la cumple y otro que la rompe.
- **Dialectos:** snapshots del YAML y análisis con `actionlint`.
- **Motor:** contra Docker real: éxito, fallo, timeout, cancelación, paralelismo y limpieza.
- **Paridad:** los mismos specs en local y en GitHub, comparando el resultado de cada stage.
- **Seguridad:** un secreto conocido no aparece en logs, historial ni argumentos.
