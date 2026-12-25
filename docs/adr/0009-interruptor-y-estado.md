# Interruptor de proveedor y estado en el PR

Estado: aceptada, 25 dic 2026

**Contexto.** Sin publicar un estado, el CI local no desbloquea un PR. Además, GitHub cuenta como correcto un job omitido.

**Decisión.** Se adoptan `CI_PROVIDER` y el contexto `ci-ok (local)`, ya usados en scripts de CI local anteriores. En modo local se exige ese contexto en la protección de rama.

**Consecuencias.** `RepoProvider` entra en 0.2, usando `gh`. Cambiar de modo implica cambiar también el check requerido.
