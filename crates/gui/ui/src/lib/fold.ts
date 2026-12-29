/** Con muchos stages, los que ya salieron bien se juntan en una sola estación. */

import type { Stage } from "./run";

export const FOLD_OVER = 10;

export function fold(stages: Stage[]): { stages: Stage[]; folded: Stage[] } {
  const done = new Set<string>();
  // Solo lo terminado cuya cadena anterior también se pliega: así el grupo no depende de nada a la vista
  for (let grew = true; grew; ) {
    grew = false;
    for (const s of stages) {
      if (s.status !== "passed" || done.has(s.name) || !s.dependsOn.every((d) => done.has(d))) continue;
      done.add(s.name);
      grew = true;
    }
  }
  if (stages.length <= FOLD_OVER || done.size < 2) return { stages, folded: [] };
  const name = `${done.size} terminados`;
  const group: Stage = { name, dependsOn: [], status: "passed", steps: [] };
  const rewired = stages
    .filter((s) => !done.has(s.name))
    .map((s) => ({ ...s, dependsOn: [...new Set(s.dependsOn.map((d) => (done.has(d) ? name : d)))] }));
  return { stages: [group, ...rewired], folded: stages.filter((s) => done.has(s.name)) };
}
