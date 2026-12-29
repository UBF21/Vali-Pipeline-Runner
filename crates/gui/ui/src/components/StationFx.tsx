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

/** Capas del caudal: corren a distinta velocidad para que el agua no se vea como un patrón repetido. */
const CURRENTS = [
  { dash: 30, gap: 30, width: 6, light: 38, blur: 2.5, seconds: 1.3 },
  { dash: 14, gap: 30, width: 2.5, light: 55, blur: 0.8, seconds: 0.8 },
  { dash: 0.1, gap: 29, width: 2.5, light: 65, blur: 0, seconds: 0.6 },
];

function Water({ path, color }: { path: string; color: string }) {
  return (
    <>
      {CURRENTS.map(({ dash, gap, width, light, blur, seconds }) => (
        <path
          key={dash}
          d={path}
          stroke={`color-mix(in srgb, white ${light}%, ${color})`}
          strokeWidth={width}
          strokeDasharray={`${dash} ${gap}`}
          style={{ "--cycle": `${dash + gap}px`, filter: `blur(${blur}px)`, animation: `stream ${seconds}s linear infinite` } as React.CSSProperties}
        />
      ))}
    </>
  );
}

/** Una vía encendida, con un velo alrededor como el de las estaciones. En marcha corre agua por dentro. */
export function LitTrack({ path, color, running }: { path: string; color: string; running: boolean }) {
  const draw = {
    initial: { pathLength: 0 },
    animate: { pathLength: 1 },
    transition: { duration: running ? 1.1 : 0.55, ease: [0.23, 1, 0.32, 1] as const },
  };
  return (
    <g>
      <motion.path d={path} stroke={veil(color, running ? 22 : 12)} strokeWidth={running ? 16 : 14} {...draw} />
      <motion.path d={path} stroke={color} strokeWidth={running ? 9 : 6} {...draw} />
      {running && <Water path={path} color={color} />}
    </g>
  );
}
