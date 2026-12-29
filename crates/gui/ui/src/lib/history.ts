/** Lo que la pantalla de historial deduce de las corridas guardadas. */

import type { RunView, StageLog } from "./bridge";
import type { StageStatus } from "./run";

export interface Lane extends StageLog {
  start: number;
  end: number;
  critical: boolean;
  state: StageStatus;
}

/** El historial guarda la etiqueta que imprime la CLI. */
const STATES: [string, StageStatus][] = [
  ["correcto", "passed"],
  ["con hallazgos", "reported"],
  ["falló", "failed"],
  ["agotó", "timedOut"],
  ["omitido", "skipped"],
  ["cancelado", "cancelled"],
];
/** Margen para dar por seguidos dos stages: el reloj de cada uno no es exacto. */
const SLACK = 1;

const stateOf = (label: string): StageStatus => STATES.find(([start]) => label.startsWith(start))?.[1] ?? "waiting";

/** Cuándo empezó cada uno; sin ese dato, justo después de lo que necesitaba. */
function starts(stages: StageLog[]): Map<string, number> {
  const byName = new Map(stages.map((s) => [s.name, s]));
  const known = new Map<string, number>();
  const startOf = (stage: StageLog, seen: Set<string>): number => {
    const saved = known.get(stage.name) ?? stage.offset;
    if (saved !== null && saved !== undefined) return saved;
    seen.add(stage.name);
    const parents = stage.depends_on.flatMap((d) => (seen.has(d) ? [] : (byName.get(d) ?? [])));
    return Math.max(0, ...parents.map((p) => startOf(p, seen) + p.seconds));
  };
  for (const stage of stages) known.set(stage.name, startOf(stage, new Set()));
  return known;
}

/** Desde el que terminó último hacia atrás, por quien hizo esperar a cada uno. */
function criticalNames(lanes: Lane[]): Set<string> {
  const ran = lanes.filter((l) => l.seconds > 0);
  const names = new Set<string>();
  let current = ran.reduce<Lane | undefined>((last, l) => (!last || l.end > last.end ? l : last), undefined);
  while (current && !names.has(current.name)) {
    names.add(current.name);
    const { start, depends_on } = current;
    const before = ran.filter((l) => !names.has(l.name) && Math.abs(l.end - start) <= SLACK);
    current = before.find((l) => depends_on.includes(l.name)) ?? before[0];
  }
  return names;
}

export function timeline(stages: StageLog[]): Lane[] {
  const start = starts(stages);
  const lanes = stages.map((s) => {
    const at = start.get(s.name) ?? 0;
    return { ...s, start: at, end: at + s.seconds, critical: false, state: stateOf(s.status) };
  });
  const critical = criticalNames(lanes);
  return lanes.map((l) => ({ ...l, critical: critical.has(l.name) }));
}

export function facts(lanes: Lane[]) {
  const total = Math.max(0, ...lanes.map((l) => l.end));
  const slowest = lanes.reduce<Lane | undefined>((top, l) => (!top || l.seconds > top.seconds ? l : top), undefined);
  const inRow = lanes.reduce((sum, l) => sum + l.seconds, 0);
  return { total, slowest, inRow, saved: Math.max(0, inRow - total) };
}

export function median(values: number[]): number {
  if (!values.length) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  const half = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[half]! : (sorted[half - 1]! + sorted[half]!) / 2;
}

/** La anterior del mismo evento; `runs` llega de la más reciente a la más antigua. */
export function previousOf(runs: RunView[], run: RunView): RunView | undefined {
  return runs.find((other) => other.id < run.id && other.event === run.event);
}

export function compare(now: StageLog[], before: StageLog[]) {
  const old = new Map(before.filter((s) => s.seconds > 0).map((s) => [s.name, s.seconds]));
  return now.flatMap((s) => {
    const was = old.get(s.name);
    return was === undefined || s.seconds === 0 ? [] : [{ name: s.name, was, now: s.seconds }];
  });
}

export function dayLabel(startedAt: number, now: Date): "Hoy" | "Ayer" | "Esta semana" | "Antes" {
  const midnight = (date: Date) => new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
  const days = Math.round((midnight(now) - midnight(new Date(startedAt * 1000))) / 86_400_000);
  if (days <= 0) return "Hoy";
  if (days === 1) return "Ayer";
  return days < 7 ? "Esta semana" : "Antes";
}
