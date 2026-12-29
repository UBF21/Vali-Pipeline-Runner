/** El mapa de metro: coloca los stages por profundidad de dependencias y traza sus vías. */

export const ORIGIN = "";
export const ROW = 92;
const MARGIN = 72;
const MIN_HEIGHT = 300;
const CURVE = 150;
/** Tramo recto al salir y al llegar, para que las vías corran en paralelo antes de abrirse. */
const LEAD = 30;
const PORT_GAP = 11;
/** Lo más que se separan dos puertos: tienen que caber dentro de una estación. */
const PORT_SPAN = 36;

export interface Node {
  name: string;
  dependsOn: string[];
}

export interface Point {
  x: number;
  y: number;
}

export interface Station extends Point {
  name: string;
}

export interface Edge {
  from: string;
  to: string;
  path: string;
}

export interface MetroLayout {
  width: number;
  height: number;
  /** `span` es lo que ocupan sus puertos de arriba abajo. */
  origin: Point & { span: number };
  stations: Station[];
  edges: Edge[];
}

/** Profundidad de cada stage. Un ciclo o una dependencia ausente no cuentan: eso lo dice la validación. */
function levels(stages: Node[]): Map<string, number> {
  const byName = new Map(stages.map((s) => [s.name, s]));
  const depth = new Map<string, number>();
  const visit = (name: string, seen: Set<string>): number => {
    const known = depth.get(name);
    if (known !== undefined) return known;
    if (seen.has(name)) return -1;
    seen.add(name);
    const parents = byName.get(name)?.dependsOn.filter((d) => byName.has(d)) ?? [];
    const level = parents.length ? Math.max(...parents.map((d) => visit(d, seen))) + 1 : 0;
    seen.delete(name);
    depth.set(name, level);
    return level;
  };
  for (const stage of stages) visit(stage.name, new Set());
  return depth;
}

function columnsOf(stages: Node[]): Node[][] {
  const depth = levels(stages);
  const columns: Node[][] = [];
  for (const stage of stages) (columns[depth.get(stage.name) ?? 0] ??= []).push(stage);
  // Sin huecos: un ciclo puede dejar una profundidad sin nadie
  return columns.filter(Boolean);
}

/** El desplazamiento vertical del puerto `index` de `count`. */
function port(index: number, count: number): number {
  const gap = Math.min(PORT_GAP, PORT_SPAN / Math.max(1, count - 1));
  return (index - (count - 1) / 2) * gap;
}

/** Las vías que salen del origen giran al empezar; las que se juntan, al llegar. */
function track(from: Point, to: Point, bendFirst: boolean): string {
  const start = `M ${from.x} ${from.y}`;
  if (from.y === to.y) return `${start} H ${to.x}`;
  const bend = Math.max(0, Math.min(CURVE, to.x - from.x - 2 * LEAD));
  const half = bend / 2;
  const turn = bendFirst ? from.x + LEAD : to.x - LEAD - bend;
  return `${start} H ${turn} C ${turn + half} ${from.y}, ${turn + half} ${to.y}, ${turn + bend} ${to.y} H ${to.x}`;
}

function place(columns: Node[][], width: number, height: number): Station[] {
  const step = (width - 2 * MARGIN) / Math.max(1, columns.length);
  return columns.flatMap((column, level) =>
    column.map((stage, row) => ({
      name: stage.name,
      x: Math.round(MARGIN + step * (level + 0.6)),
      y: height / 2 + (row - (column.length - 1) / 2) * ROW,
    })),
  );
}

function connect(stages: Node[], stations: Station[], origin: Point): Edge[] {
  const at = new Map(stations.map((s) => [s.name, s]));
  const parentsOf = (stage: Node) => stage.dependsOn.flatMap((d) => at.get(d) ?? []).sort((a, b) => a.y - b.y);
  const roots = stages.filter((s) => !parentsOf(s).length).map((s) => at.get(s.name)!).sort((a, b) => a.y - b.y);
  return stages.flatMap((stage) => {
    const target = at.get(stage.name)!;
    const parents = parentsOf(stage);
    if (!parents.length) {
      const from = { x: origin.x, y: origin.y + port(roots.indexOf(target), roots.length) };
      return [{ from: ORIGIN, to: stage.name, path: track(from, target, true) }];
    }
    return parents.map((source, i) => {
      const to = { x: target.x, y: target.y + port(i, parents.length) };
      return { from: source.name, to: stage.name, path: track(source, to, false) };
    });
  });
}

export function layout(stages: Node[], width: number): MetroLayout {
  const columns = columnsOf(stages);
  const tallest = Math.max(0, ...columns.map((c) => c.length));
  const height = Math.max(MIN_HEIGHT, tallest * ROW + ROW / 2);
  const start = { x: MARGIN, y: height / 2 };
  const stations = place(columns, width, height);
  const edges = connect(stages, stations, start);
  const roots = edges.filter((e) => e.from === ORIGIN).length;
  const span = roots ? port(roots - 1, roots) - port(0, roots) : 0;
  return { width, height, origin: { ...start, span }, stations, edges };
}
