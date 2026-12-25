# Environment compuesto por identidad, registro y destino

Estado: aceptada, 25 dic 2026

**Contexto.** Se empieza por AWS, pero VPS y Azure deben entrar sin rehacer el modelo.

**Decisión.** Cada environment combina `identity`, `registry` y `target`. Cada plataforma es un crate que implementa los puertos y compila sus acciones a scripts.

**Consecuencias.** La etapa de Azure sirve de prueba: si obliga a cambiar `core` o el motor, el diseño falló.
