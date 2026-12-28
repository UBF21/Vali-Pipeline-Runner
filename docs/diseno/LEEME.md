# Diseño aprobado

Aprobado el 28 de diciembre de 2026. `aprobado/` es la copia exacta de la versión publicada en el
lienzo (versión `1798494290-ac3b`). No se edita: si el diseño cambia, se aprueba y se copia de nuevo.

Los `.dc.html` necesitan el `support.js` del lienzo para ejecutarse. Aquí sirven como especificación:
medidas, colores, animaciones y comportamiento están escritos en el propio marcado y en su script.

| Archivo | Pantalla |
|---|---|
| `Corrida.dc.html` | Corrida en vivo, consola superpuesta, «Ahora mismo» |
| `CorridaOscura.dc.html` | La misma en oscuro |
| `Historial.dc.html` | Historial y detalle de una corrida |
| `Ambientes.dc.html` | Dónde está cada cambio, trayecto y marcha atrás |
| `Estados.dc.html` | Animaciones de cada estado de un stage |
| `Escala.dc.html` | La corrida con muchos stages |
| `Main`, `Mapa`, `Tiempo` | Primera iteración, descartada; queda como referencia |

## Reglas acordadas

- Lenguaje de mapa de metro: vías gruesas y estaciones redondas. Sin tarjetas clásicas, tampoco con muchos stages.
- Paleta apagada. Sin anillos ni bordes negros al seleccionar: solo un halo suave.
- La consola es un panel superpuesto que no mueve el grafo. Cerrada, solo queda el botón de terminal.
- La barra lateral del historial se colapsa con animación y, colapsada, no muestra elementos.
- Más de siete pasos se agrupan en una estación que enseña su contenido al pasar el cursor.

## Paleta y tipografía

| Uso | Color |
|---|---|
| Tinta | `#1f2328` |
| Texto secundario | `#5d5e69` |
| Fondo | `#fbfbfc` |
| Vía pendiente | `#d8dce2` |
| Tu máquina / correcto | `#4a6f8a` |
| Nube | `#8b93a7` |
| En marcha / aviso | `#a8793a` |
| Fallo | `#a8504a` |
| Verde | `#4f7d62` |
| Prod | `#6b6288` |

Bricolage Grotesque para títulos, Geist para texto y Geist Mono para código.

`Estados.dc.html` usa azul `#4a6f8a` para «en marcha» y verde `#3f7a5c` para «correcto», distinto de las
demás pantallas. Está sin unificar.
