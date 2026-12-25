# Plantillas recomendadas solo con evidencia

Estado: aceptada, 25 dic 2026

**Contexto.** Hay comprobaciones útiles para cualquier stack, pero un paso vacío, como tests en un repo sin tests, sale en verde y engaña.

**Decisión.** `init` propone plantillas según los archivos del repo e informa lo omitido. Se copian al spec como pasos normales, con su versión. Pueden bloquear o solo informar.

**Consecuencias.** El spec crece, pero no hay comportamiento oculto. Actualizar una plantilla es una acción explícita.
