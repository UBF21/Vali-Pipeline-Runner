import { afterEach, describe, expect, it, vi } from "vitest";

import type { RunMessage } from "./bridge";
import { demo } from "./demo";
import { applyLines, emptyRun } from "./run";

describe("demo", () => {
  afterEach(() => vi.useRealTimers());

  it("cuenta una corrida con el mismo formato que la CLI y se puede cancelar", async () => {
    vi.useFakeTimers();
    const messages: RunMessage[] = [];

    await demo.startRun("", "push", (m) => messages.push(m));
    vi.advanceTimersByTime(10_000);
    await demo.cancelRun();

    const lines = messages.flatMap((m) => (m.kind === "line" ? [m.text] : []));
    const run = applyLines(emptyRun, lines, 0);
    expect(run.notices).toEqual([]);
    expect(run.stages.map((s) => s.status)).toEqual(["passed", "passed", "running", "running", "waiting"]);
    expect(messages.at(-1)).toEqual({ kind: "finished", code: 130 });
  });
});
