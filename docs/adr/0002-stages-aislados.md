# Stages aislados con artefactos explícitos

Estado: aceptada, 25 dic 2026

**Contexto.** Un volumen compartido oculta dependencias que fallan en la nube y permite que stages paralelos se pisen.

**Decisión.** Un contenedor por stage, cada uno con su copia limpia del commit. Solo se comparten los artefactos declarados. Sustituye al volumen de workspace compartido.

**Consecuencias.** Se repite la instalación de dependencias, compensada con caché. A cambio, lo que falla en la nube falla en local.
