import { motion } from "motion/react";

/** Subtonos de un color de la paleta: la profundidad sale de mezclarlo, no de colores nuevos. */
export const tone = {
  light: (color: string) => `color-mix(in oklab, ${color} 62%, white)`,
  deep: (color: string) => `color-mix(in oklab, ${color} 78%, black)`,
  veil: (color: string, amount: number) => `color-mix(in srgb, ${color} ${amount}%, transparent)`,
};

/** El relleno de una estación con color: luz arriba a la izquierda y sombra abajo. */
export function volume(color: string): string {
  return `radial-gradient(circle at 32% 26%, ${tone.light(color)} 0%, ${color} 46%, ${tone.deep(color)} 100%)`;
}

function Wave({ color, delay }: { color: string; delay: number }) {
  return (
    <motion.span
      className="absolute inset-0 rounded-full border-2"
      style={{ borderColor: color, background: tone.veil(color, 20) }}
      initial={{ scale: 1, opacity: 0 }}
      animate={{ scale: [1, 2.3], opacity: [0.55, 0] }}
      transition={{ duration: 2.4, delay, repeat: Infinity, ease: "easeOut" }}
    />
  );
}

function Orbit({ radius, dash, width, color, seconds, turn }: OrbitProps) {
  return (
    <motion.svg
      className="absolute top-1/2 left-1/2 -mt-12 -ml-12"
      width="96"
      height="96"
      viewBox="0 0 96 96"
      fill="none"
      animate={{ rotate: turn * 360 }}
      transition={{ duration: seconds, repeat: Infinity, ease: "linear" }}
    >
      <circle cx="48" cy="48" r={radius} stroke={color} strokeWidth={width} strokeDasharray={dash} strokeLinecap="round" />
    </motion.svg>
  );
}

interface OrbitProps {
  radius: number;
  dash: string;
  width: number;
  color: string;
  seconds: number;
  turn: 1 | -1;
}

/** Lo que rodea a una estación en marcha: velos que respiran, ondas y dos arcos en sentidos opuestos. */
export function Running({ color }: { color: string }) {
  return (
    <span className="pointer-events-none absolute inset-0" aria-hidden="true">
      <motion.span
        className="absolute -inset-3 rounded-full"
        style={{ background: `radial-gradient(circle, ${tone.veil(color, 38)} 45%, ${tone.veil(color, 14)} 62%, transparent 72%)` }}
        animate={{ scale: [1, 1.12, 1] }}
        transition={{ duration: 2.4, repeat: Infinity, ease: "easeInOut" }}
      />
      <Wave color={color} delay={0} />
      <Wave color={tone.light(color)} delay={0.8} />
      <Wave color={tone.deep(color)} delay={1.6} />
      <Orbit radius={36} dash="54 172" width={3.5} color={tone.deep(color)} seconds={1.8} turn={1} />
      <Orbit radius={42} dash="18 48" width={2} color={tone.light(color)} seconds={6} turn={-1} />
    </span>
  );
}

/** Un destello que sale al terminar bien. */
export function Burst({ color }: { color: string }) {
  return (
    <motion.span
      className="pointer-events-none absolute inset-0 rounded-full border-4"
      style={{ borderColor: color }}
      initial={{ scale: 0.9, opacity: 0.8 }}
      animate={{ scale: 2.1, opacity: 0 }}
      transition={{ duration: 0.7, ease: "easeOut" }}
      aria-hidden="true"
    />
  );
}

/** Una vía encendida: borde oscuro, cuerpo y brillo; en marcha, además, un destello que la recorre. */
export function LitTrack({ path, color, running }: { path: string; color: string; running: boolean }) {
  const draw = { initial: { pathLength: 0 }, animate: { pathLength: 1 }, transition: { duration: 0.45 } };
  return (
    <g>
      <motion.path d={path} stroke={tone.deep(color)} strokeWidth={12} {...draw} />
      <motion.path d={path} stroke={color} strokeWidth={8} {...draw} />
      <motion.path d={path} stroke={tone.light(color)} strokeWidth={2} {...draw} />
      {running && (
        <>
          <path d={path} pathLength={100} stroke={tone.veil("white", 55)} strokeWidth={8} strokeDasharray="14 86" style={{ animation: "glide 1.8s linear infinite" }} />
          <path d={path} stroke="#ffffff" strokeWidth={3} strokeDasharray="2 16" style={{ animation: "flow .9s linear infinite" }} />
        </>
      )}
    </g>
  );
}
