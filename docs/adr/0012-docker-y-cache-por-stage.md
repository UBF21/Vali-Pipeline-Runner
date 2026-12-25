# Docker y caché propios de cada stage

Estado: aceptada, 25 dic 2026

**Contexto.** Con el socket de la máquina, los contenedores que creaba un paso sobrevivían y el stage controlaba todo Docker. Con una caché común, código sin revisar podía alterar las herramientas que luego usaría un despliegue.

**Decisión.** Un stage con `docker: true` arranca su propio daemon (la caché de imágenes y de build sí persiste) (`docker:29-dind`) en su red, con el código en la misma ruta. Las cachés se separan por repo, evento, acceso y stage. Cada artefacto tiene su volumen y solo lo montan quien lo produce y quien lo consume.

**Consecuencias.** Desaparece la regla V13. El daemon necesita un contenedor privilegiado. Se usa más disco y red la primera vez. Dos corridas simultáneas del mismo stage no comparten caché de imágenes: la segunda va sin ella.
