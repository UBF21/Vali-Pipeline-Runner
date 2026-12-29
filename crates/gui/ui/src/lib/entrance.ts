import type { TargetAndTransition, Transition } from "motion/react";

import type { StageStatus } from "./run";

export interface Entrance {
  initial: TargetAndTransition;
  animate: TargetAndTransition;
  transition: Transition;
}

const POP: Entrance = {
  initial: { scale: 0.6, opacity: 0 },
  animate: { scale: 1, opacity: 1 },
  transition: { type: "spring", duration: 0.45, bounce: 0.3 },
};

/** Cómo entra el icono de cada estado (tablero «Estados» del diseño). */
const BY_STATUS: Partial<Record<StageStatus, Entrance>> = {
  // El aviso cae y se balancea
  reported: {
    initial: { y: -14, opacity: 0, rotate: 0 },
    animate: { y: 0, opacity: 1, rotate: [0, -9, 6, 0] },
    transition: { duration: 0.55, ease: "easeOut" },
  },
  // El reloj da la vuelta hasta agotarse
  timedOut: { initial: { rotate: -360, opacity: 0 }, animate: { rotate: 0, opacity: 1 }, transition: { duration: 0.8, ease: "easeInOut" } },
  skipped: { initial: { x: -10, opacity: 0 }, animate: { x: 0, opacity: 1 }, transition: { duration: 0.3 } },
};

export const entrance = (status: StageStatus): Entrance => BY_STATUS[status] ?? POP;
