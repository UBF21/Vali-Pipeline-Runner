# Un plan común para local y nube

Estado: aceptada, 25 dic 2026

**Contexto.** El alcance original decía que local y GitHub ejecutan el mismo archivo, pero el motor recibía el spec y GitHub el YAML: dos traducciones que pueden divergir.

**Decisión.** El spec se compila a un ExecutionPlan. Cada acción es un script POSIX `sh` que ejecutan ambos. Lo nativo se limita a código, herramientas, caché y login.

**Consecuencias.** Los dialectos quedan pequeños y se renuncia a parte del marketplace de GitHub. Hacen falta tests de paridad para lo nativo.
