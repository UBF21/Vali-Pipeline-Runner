/** La corrida en vivo, armada con las líneas que escribe `vali-pipeline run --events`. */

export const KEPT_LINES = 5000;

export type StageStatus =
  | "waiting"
  | "running"
  | "passed"
  | "reported"
  | "failed"
  | "timedOut"
  | "skipped"
  | "cancelled";

export interface Step {
  name: string;
  lines: string[];
  ok?: boolean;
  seconds?: number;
}

export interface Stage {
  name: string;
  dependsOn: string[];
  status: StageStatus;
  startedAt?: number;
  seconds?: number;
  steps: Step[];
}

export interface Run {
  stages: Stage[];
  /** Lo que no es un evento: errores antes de arrancar, avisos sueltos. */
  notices: string[];
  result?: "passed" | "failed" | "cancelled";
}

interface Events {
  plan: { stages: { name: string; dependsOn: string[] }[] };
  preparing: { message: string };
  warning: { message: string };
  stageStarted: { stage: string };
  stepStarted: { stage: string; step: string };
  output: { stage: string; line: string };
  stepFinished: { stage: string; ok: boolean; seconds: number };
  stageProblem: { stage: string; message: string };
  stageFinished: { stage: string; status: StageStatus; seconds: number };
  /** Lo añade la aplicación cuando el proceso termina, haya dicho o no cómo. */
  exited: object;
  finished: { result: NonNullable<Run["result"]>; stages: { name: string; status: StageStatus }[] };
}

/** Un lote en construcción: copia solo los stages que cambian, porque puede traer miles de líneas. */
class Draft {
  stages: Stage[];
  notices: string[];
  result: Run["result"];
  private readonly touched = new Map<string, Stage>();

  constructor(
    run: Run,
    readonly now: number,
  ) {
    this.stages = run.stages;
    this.notices = run.notices;
    this.result = run.result;
  }

  replace(stages: Stage[]): void {
    this.stages = stages;
    this.touched.clear();
  }

  stage(name: string): Stage | undefined {
    const known = this.touched.get(name);
    if (known) return known;
    const current = this.stages.find((s) => s.name === name);
    if (!current) return undefined;
    const copy = { ...current, steps: current.steps.map((s) => ({ ...s, lines: [...s.lines] })) };
    this.stages = this.stages.map((s) => (s.name === name ? copy : s));
    this.touched.set(name, copy);
    return copy;
  }

  note(text: string): void {
    this.notices = [...this.notices, text].slice(-KEPT_LINES);
  }

  finish(): Run {
    for (const changed of this.touched.values()) changed.steps.forEach((step) => trim(step, KEPT_LINES));
    return { stages: this.stages, notices: this.notices, result: this.result };
  }
}

function trim(step: Step, limit: number): void {
  if (step.lines.length > limit) step.lines.splice(0, step.lines.length - KEPT_LINES);
}

function lastStep(stage: Stage): Step {
  const step = stage.steps.at(-1);
  if (step) return step;
  const unnamed = { name: "", lines: [] };
  stage.steps.push(unnamed);
  return unnamed;
}

function addLine(stage: Stage, line: string): void {
  const step = lastStep(stage);
  step.lines.push(line);
  // El recorte va de golpe al doble, para no mover el arreglo en cada línea
  trim(step, 2 * KEPT_LINES);
}

type Handlers = { [K in keyof Events]: (draft: Draft, event: Events[K]) => void };

/** Lo que cambia un stage concreto; si no está en el plan, se ignora. */
function onStage<E extends { stage: string }>(change: (stage: Stage, event: E, now: number) => void) {
  return (draft: Draft, event: E) => {
    const stage = draft.stage(event.stage);
    if (stage) change(stage, event, draft.now);
  };
}

const HANDLERS: Handlers = {
  plan: (draft, event) => draft.replace(event.stages.map((s) => ({ ...s, status: "waiting", steps: [] }))),
  preparing: (draft, event) => draft.note(event.message),
  warning: (draft, event) => draft.note(event.message),
  stageStarted: onStage((stage, _, now) => Object.assign(stage, { status: "running", startedAt: now })),
  stepStarted: onStage<Events["stepStarted"]>((stage, event) => stage.steps.push({ name: event.step, lines: [] })),
  output: onStage<Events["output"]>((stage, event) => addLine(stage, event.line)),
  stepFinished: onStage<Events["stepFinished"]>((stage, { ok, seconds }) =>
    Object.assign(lastStep(stage), { ok, seconds }),
  ),
  stageProblem: onStage<Events["stageProblem"]>((stage, event) => addLine(stage, event.message)),
  stageFinished: onStage<Events["stageFinished"]>((stage, { status, seconds }) =>
    Object.assign(stage, { status, seconds }),
  ),
  exited: (draft) => {
    const left: Partial<Record<StageStatus, StageStatus>> = { running: "failed", waiting: "skipped" };
    for (const { name, status } of draft.stages) {
      const end = left[status];
      if (end) Object.assign(draft.stage(name) ?? {}, { status: end });
    }
  },
  finished: (draft, event) => {
    draft.result = event.result;
    for (const end of event.stages) Object.assign(draft.stage(end.name) ?? {}, { status: end.status });
  },
};

export const emptyRun: Run = { stages: [], notices: [] };

function parse(line: string): { type: keyof Events } | null {
  if (!line.startsWith("{")) return null;
  try {
    const value = JSON.parse(line) as { type: keyof Events };
    return Object.hasOwn(HANDLERS, value.type) ? value : null;
  } catch {
    // Una línea que solo parece JSON es salida corriente: se muestra como aviso
    return null;
  }
}

export function applyLines(run: Run, lines: string[], now: number): Run {
  const draft = new Draft(run, now);
  for (const line of lines) {
    const event = parse(line);
    if (event) (HANDLERS[event.type] as (d: Draft, e: unknown) => void)(draft, event);
    else draft.note(line);
  }
  return draft.finish();
}
