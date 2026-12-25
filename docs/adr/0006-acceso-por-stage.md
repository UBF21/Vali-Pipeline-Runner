# Acceso declarado por stage

Estado: aceptada, 25 dic 2026

**Contexto.** Un PR ejecuta código aún no revisado y no debe ver credenciales de despliegue.

**Decisión.** Cada stage declara `access` none, plan o deploy. El validador prohíbe deploy en eventos de PR.

**Consecuencias.** Se necesitan dos identidades por environment en la nube: lectura y despliegue.
