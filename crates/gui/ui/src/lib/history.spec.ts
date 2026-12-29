import { describe, expect, it } from "vitest";

import type { RunView, StageLog } from "./bridge";
import { compare, dayLabel, facts, median, previousOf, timeline } from "./history";

const log = (name: string, seconds: number, offset: number | null, depends_on: string[] = []): StageLog => ({
  name,
  seconds,
  offset,
  depends_on,
  status: "correcto",
  log: "",
});
const run = (id: number, event: string, seconds: number, result: RunView["result"] = "correcta"): RunView => ({
  id,
  event,
  seconds,
  result,
  started_at: 0,
  commit: "abc",
  subject: "",
  author: "",
});

describe("history", () => {
  it("marca el camino crítico: la cadena que decidió cuánto tardó", () => {
    const stages = timeline([log("corto", 10, 0), log("largo", 30, 0), log("fin", 5, 30, ["corto", "largo"])]);

    expect(stages.filter((s) => s.critical).map((s) => s.name)).toEqual(["largo", "fin"]);
  });

  it("sigue la espera por turno aunque no haya dependencia", () => {
    const stages = timeline([log("a", 20, 0), log("b", 10, 20)]);

    expect(stages.every((s) => s.critical)).toBe(true);
  });

  it("sin tiempos de inicio los coloca según las dependencias", () => {
    const stages = timeline([log("a", 10, null), log("b", 5, null, ["a"])]);

    expect(stages.map((s) => s.start)).toEqual([0, 10]);
  });

  it("resume el más lento y lo ahorrado al correr a la vez", () => {
    const summary = facts(timeline([log("a", 30, 0), log("b", 20, 0)]));

    expect([summary.slowest?.name, summary.saved, summary.total]).toEqual(["a", 20, 30]);
  });

  it("compara con la corrida anterior del mismo evento, stage por stage", () => {
    const runs = [run(3, "Push", 40), run(2, "PullRequest", 99), run(1, "Push", 60)];

    expect(previousOf(runs, runs[0]!)?.id).toBe(1);
    expect(compare([log("a", 10, 0), log("b", 4, 0)], [log("a", 25, 0)])).toEqual([{ name: "a", was: 25, now: 10 }]);
  });

  it("calcula la mediana y nombra los días", () => {
    const now = new Date(2026, 11, 29, 12);
    const at = (day: number) => new Date(2026, 11, day, 9).getTime() / 1000;

    expect([median([3, 1, 2]), median([4, 2]), median([])]).toEqual([2, 3, 0]);
    expect([29, 28, 25, 1].map((d) => dayLabel(at(d), now))).toEqual(["Hoy", "Ayer", "Esta semana", "Antes"]);
  });
});
