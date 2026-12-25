# El código entra por git bundle

Estado: aceptada, 25 dic 2026

**Contexto.** Montar carpetas de Windows trae CRLF, lentitud y rutas incompatibles; los clones en disco se acumulan.

**Decisión.** El commit viaja como bundle por stdin a un volumen de Docker. Probado con un repo real: mismo SHA y 0 archivos CRLF.

**Consecuencias.** Se prueba el commit, no la carpeta. Los cambios sin commit necesitan `--dirty`, que no publica ni despliega.
