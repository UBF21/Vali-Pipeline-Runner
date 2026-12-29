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

/** Los tramos de la estela, del más largo y tenue al más corto y pleno; todos con la misma cabeza. */
const TAIL = [
  { length: 30, amount: 35 },
  { length: 18, amount: 65 },
  { length: 8, amount: 100 },
];

function Comet({ path, color }: { path: string; color: string }) {
  return (
    <>
      {TAIL.map(({ length, amount }) => (
        <path
          key={length}
          d={path}
          pathLength={100}
          stroke={veil(color, amount)}
          strokeWidth={6}
          strokeDasharray={`${length} ${100 - length}`}
          style={{ "--from": length, animation: "glide 1.8s linear infinite" } as React.CSSProperties}
        />
      ))}
      <path
        d={path}
        pathLength={100}
        stroke="#ffffff"
        strokeWidth={2.5}
        strokeDasharray="0.01 99.99"
        style={{ "--from": 0, animation: "glide 1.8s linear infinite" } as React.CSSProperties}
      />
    </>
  );
}

/** Una vía encendida, con un velo alrededor como el de las estaciones. En marcha la recorre una estela. */
export function LitTrack({ path, color, running }: { path: string; color: string; running: boolean }) {
  const draw = {
    initial: { pathLength: 0 },
    animate: { pathLength: 1 },
    transition: { duration: 0.55, ease: [0.23, 1, 0.32, 1] as const },
  };
  return (
    <g>
      <motion.path d={path} stroke={veil(color, 12)} strokeWidth={14} {...draw} />
      <motion.path d={path} stroke={running ? veil(color, 24) : color} strokeWidth={6} {...draw} />
      {running && <Comet path={path} color={color} />}
    </g>
  );
}
