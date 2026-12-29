import { describe, expect, it } from "vitest";

import { applyLines, emptyRun, KEPT_LINES } from "./run";

const line = (event: object) => JSON.stringify(event);
const plan = line({
  type: "plan",
  stages: [
    { name: "uno", dependsOn: [] },
    { name: "dos", dependsOn: ["uno"] },
  ],
  omitted: [],
});

describe("applyLines", () => {
  it("toma el grafo del plan", () => {
    const run = applyLines(emptyRun, [plan], 0);

    expect(run.stages.map((s) => [s.name, s.status, s.dependsOn])).toEqual([
      ["uno", "waiting", []],
      ["dos", "waiting", ["uno"]],
    ]);
  });

  it("sigue un stage con sus pasos y salida", () => {
    const run = applyLines(
      emptyRun,
      [
        plan,
        line({ type: "stageStarted", stage: "uno" }),
        line({ type: "stepStarted", stage: "uno", step: "Tests" }),
        line({ type: "output", stage: "uno", line: "ok 1" }),
        line({ type: "stepFinished", stage: "uno", step: "Tests", ok: true, seconds: 2 }),
        line({ type: "stageFinished", stage: "uno", status: "passed", seconds: 3 }),
      ],
      1000,
    );

    expect(run.stages[0]).toMatchObject({ status: "passed", seconds: 3, startedAt: 1000 });
    expect(run.stages[0]?.steps).toEqual([{ name: "Tests", lines: ["ok 1"], ok: true, seconds: 2 }]);
  });

  it("no cambia el estado anterior", () => {
    const before = applyLines(emptyRun, [plan], 0);

    applyLines(before, [line({ type: "output", stage: "uno", line: "a" })], 0);

    expect(before.stages[0]?.steps).toEqual([]);
  });

  it("guarda como aviso lo que no es un evento", () => {
    const run = applyLines(emptyRun, ["Docker no responde", "{roto"], 0);

    expect(run.notices).toEqual(["Docker no responde", "{roto"]);
  });

  it("al terminar marca los que nunca empezaron", () => {
    const run = applyLines(
      emptyRun,
      [
        plan,
        line({
          type: "finished",
          result: "failed",
          stages: [
            { name: "uno", status: "failed" },
            { name: "dos", status: "skipped" },
          ],
        }),
      ],
      0,
    );

    expect(run.result).toBe("failed");
    expect(run.stages[1]?.status).toBe("skipped");
  });

  it("si el proceso muere sin decir cómo acabó, nada queda en marcha", () => {
    const run = applyLines(emptyRun, [plan, line({ type: "stageStarted", stage: "uno" }), line({ type: "exited" })], 0);

    expect(run.stages.map((s) => s.status)).toEqual(["failed", "skipped"]);
  });

  it("no crece sin límite con un paso ruidoso", () => {
    const noisy = Array.from({ length: KEPT_LINES + 10 }, (_, i) => line({ type: "output", stage: "uno", line: `${i}` }));

    const run = applyLines(emptyRun, [plan, ...noisy], 0);

    expect(run.stages[0]?.steps[0]?.lines).toHaveLength(KEPT_LINES);
    expect(run.stages[0]?.steps[0]?.lines.at(-1)).toBe(`${KEPT_LINES + 9}`);
  });
});
