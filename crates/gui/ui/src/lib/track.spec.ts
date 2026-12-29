import { describe, expect, it } from "vitest";

import { slots } from "./track";

const steps = (count: number) => Array.from({ length: count }, (_, i) => `paso${i + 1}`);

describe("slots", () => {
  it("con pocos pasos enseña todos", () => {
    expect(slots(steps(7)).map((s) => s.name)).toEqual(steps(7));
  });

  it("con muchos deja siete posiciones y agrupa los últimos", () => {
    const shown = slots(steps(15));

    expect(shown).toHaveLength(7);
    expect(shown.at(-1)).toEqual({ name: "9 pasos más", items: steps(15).slice(6) });
  });
});
