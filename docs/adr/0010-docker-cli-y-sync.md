# CLI de Docker e hilos, sin async

Estado: aceptada, 25 dic 2026

**Contexto.** El motor necesita paralelismo moderado y manejar bien la salida y las señales.

**Decisión.** Se invoca el binario `docker` con `std::process` e hilos. Los recursos se marcan con etiquetas para poder limpiarlos.

**Consecuencias.** Sin tokio ni bollard. Los errores se detectan por código de salida, así que hay que probarlos contra Docker real.
