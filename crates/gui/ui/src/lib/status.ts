import {
  Box,
  Check,
  Database,
  FlaskConical,
  type LucideIcon,
  Package,
  Rocket,
  ShieldCheck,
  SkipForward,
  Square,
  Timer,
  TriangleAlert,
  Upload,
  X,
} from "lucide-react";

import type { StageStatus } from "./run";

interface Look {
  label: string;
  color: string;
  /** El icono del estado; sin él la estación enseña el del stage. */
  icon?: LucideIcon;
}

export const LOOK: Record<StageStatus, Look> = {
  waiting: { label: "espera", color: "var(--rail)" },
  running: { label: "en marcha", color: "var(--busy)" },
  passed: { label: "correcto", color: "var(--local)", icon: Check },
  reported: { label: "con avisos", color: "var(--busy)", icon: TriangleAlert },
  failed: { label: "falló", color: "var(--bad)", icon: X },
  timedOut: { label: "tiempo agotado", color: "var(--timeout)", icon: Timer },
  skipped: { label: "omitido", color: "var(--cloud)", icon: SkipForward },
  cancelled: { label: "cancelado", color: "var(--cloud)", icon: Square },
};

const BY_NAME: [RegExp, LucideIcon][] = [
  [/secur|segur|revis|lint|estatic|scan/, ShieldCheck],
  [/integra|datos|migra|base/, Database],
  [/test|calidad|prueba|quality/, FlaskConical],
  [/imagen|image|build|compil/, Package],
  [/public|push|upload|subir/, Upload],
  [/deploy|despl/, Rocket],
];

/** El spec no dice qué hace un stage: el icono sale de su nombre. */
export function stageIcon(name: string): LucideIcon {
  return BY_NAME.find(([pattern]) => pattern.test(name.toLowerCase()))?.[1] ?? Box;
}

export function clock(seconds: number): string {
  const whole = Math.max(0, Math.floor(seconds));
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}`;
}
