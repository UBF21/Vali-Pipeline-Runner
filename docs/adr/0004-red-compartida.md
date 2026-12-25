# Servicios en la misma red del stage

Estado: aceptada, 25 dic 2026

**Contexto.** En GitHub un servicio se alcanza por `localhost` o por su nombre según el tipo de job.

**Decisión.** Un contenedor auxiliar posee la red; stage y servicios se unen a ella. Probado con Postgres por ambos nombres.

**Consecuencias.** Dos servicios de un stage no pueden escuchar en el mismo puerto interno.
