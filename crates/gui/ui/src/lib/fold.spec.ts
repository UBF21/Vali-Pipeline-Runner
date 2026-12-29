import { describe, expect, it } from "vitest";

import { fold, FOLD_OVER } from "./fold";
import type { Stage } from "./run";

const stage = (name: string, status: Stage["status"], ...dependsOn: string[]): Stage => ({ name, status, dependsOn, steps: [] });
const many = (status: Stage["status"], count: number) => Array.from({ length: count }, (_, i) => stage(`s${i}`, status));

describe("fold", () => {
  it("con pocos stages no toca nada", () => {
    const stages = many("passed", FOLD_OVER);

    expect(fold(stages)).toEqual({ stages, folded: [] });
  });

  it("con muchos junta los terminados y rehace las dependencias", () => {
    const stages = [...many("passed", FOLD_OVER), stage("corre", "running"), stage("fin", "waiting", "s0", "corre")];

    const result = fold(stages);

    expect(result.folded).toHaveLength(FOLD_OVER);
    expect(result.stages.map((s) => [s.name, s.dependsOn])).toEqual([
      [`${FOLD_OVER} terminados`, []],
      ["corre", []],
      ["fin", [`${FOLD_OVER} terminados`, "corre"]],
    ]);
    expect(result.stages[0]?.status).toBe("passed");
  });

  it("no junta los que dependen de algo que sigue a la vista", () => {
    const stages = [...many("passed", FOLD_OVER), stage("aviso", "failed"), stage("despues", "passed", "aviso")];

    expect(fold(stages).stages.map((s) => s.name)).toContain("despues");
  });
});
