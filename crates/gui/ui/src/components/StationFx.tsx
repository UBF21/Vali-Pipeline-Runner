import { motion } from "motion/react";

/** La profundidad sale de capas planas del mismo color, sin brillos ni sombras. */
export const veil = (color: string, amount: number) => `color-mix(in srgb, ${color} ${amount}%, transparent)`;

/** Recorta un disco y deja solo un aro de este grosor. */
const ring = (thickness: number) => `radial-gradient(farthest-side, transparent calc(100% - ${thickness}px), #000 calc(100% - ${thickness - 0.5}px))`;

/** Lo que rodea a una estación en marcha: una estela que gira y un solo pulso tenue. */
export function Running({ color }: { color: string }) {
  return (
    <span className="pointer-events-none absolute inset-0" aria-hidden="true">
      <motion.span
        className="absolute -inset-2 rounded-full border"
        style={{ borderColor: color }}
        animate={{ scale: [1, 1.55], opacity: [0.45, 0] }}
        transition={{ duration: 2.2, repeat: Infinity, ease: [0.23, 1, 0.32, 1] }}
      />
      <motion.span
        className="absolute -inset-2 rounded-full"
        style={{ background: `conic-gradient(from 0deg, transparent 20%, ${veil(color, 25)} 55%, ${color} 100%)`, mask: ring(3) }}
        animate={{ rotate: 360 }}
        transition={{ duration: 1.5, repeat: Infinity, ease: "linear" }}
      />
    </span>
  );
}

/** Un aro fino que se abre al terminar bien. */
export function Burst({ color }: { color: string }) {
  return (
    <motion.span
      className="pointer-events-none absolute inset-0 rounded-full border"
      style={{ borderColor: color }}
      initial={{ scale: 1, opacity: 0.7 }}
      animate={{ scale: 1.7, opacity: 0 }}
      transition={{ duration: 0.8, ease: [0.23, 1, 0.32, 1] }}
      aria-hidden="true"
    />
  );
}

/** Una vía encendida. En marcha va en tono suave y la recorre un tramo pleno. */
export function LitTrack({ path, color, running }: { path: string; color: string; running: boolean }) {
  return (
    <g>
      <motion.path
        d={path}
        stroke={running ? veil(color, 32) : color}
        strokeWidth={8}
        initial={{ pathLength: 0 }}
        animate={{ pathLength: 1 }}
        transition={{ duration: 0.5, ease: [0.23, 1, 0.32, 1] }}
      />
      {running && (
        <path d={path} pathLength={100} stroke={color} strokeWidth={8} strokeDasharray="22 78" style={{ animation: "glide 1.6s linear infinite" }} />
      )}
    </g>
  );
}
