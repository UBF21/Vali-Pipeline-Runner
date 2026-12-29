import { describe, expect, it } from "vitest";

import { layout, ORIGIN, ROW } from "./layout";

const stage = (name: string, ...dependsOn: string[]) => ({ name, dependsOn });

describe("layout", () => {
  it("pone cada stage a la derecha de aquello de lo que depende", () => {
    const map = layout([stage("a"), stage("b"), stage("c", "a", "b"), stage("d", "c")], 1200);
    const x = (name: string) => map.stations.find((s) => s.name === name)!.x;

    expect(x("a")).toBe(x("b"));
    expect(x("c")).toBeGreaterThan(x("a"));
    expect(x("d")).toBeGreaterThan(x("c"));
    expect(x("d")).toBeLessThan(1200);
  });

  it("une con el origen lo que no depende de nada", () => {
    const map = layout([stage("a"), stage("b", "a")], 1200);

    expect(map.edges.map((e) => [e.from, e.to])).toEqual([
      [ORIGIN, "a"],
      ["a", "b"],
    ]);
    expect(map.edges[0]?.path.startsWith(`M ${map.origin.x} ${map.origin.y}`)).toBe(true);
  });

  it("crece en alto con muchos stages a la vez, sin encimarlos", () => {
    const many = Array.from({ length: 40 }, (_, i) => stage(`s${i}`));

    const map = layout(many, 1200);

    expect(map.height).toBeGreaterThanOrEqual(40 * ROW);
    expect(new Set(map.stations.map((s) => s.y)).size).toBe(40);
  });

  it("no se cuelga con un ciclo ni con una dependencia que no está", () => {
    const map = layout([stage("a", "b"), stage("b", "a"), stage("c", "fantasma")], 1200);

    expect(map.stations).toHaveLength(3);
    expect(map.edges.some((e) => e.from === "fantasma")).toBe(false);
  });

  it("cada vía sale y llega por su propio puerto, sin amontonarse", () => {
    const map = layout([stage("a"), stage("b"), stage("c"), stage("d", "a", "b", "c")], 1200);
    const starts = map.edges.filter((e) => e.from === ORIGIN).map((e) => e.path.split(" H ")[0]);
    const ends = map.edges.filter((e) => e.to === "d").map((e) => e.path.split(" ").slice(-3).join(" "));

    expect(new Set(starts).size).toBe(3);
    expect(new Set(ends).size).toBe(3);
    expect(map.origin.span).toBeGreaterThan(0);
  });

  it("sin stages no dibuja nada", () => {
    expect(layout([], 1200).stations).toEqual([]);
  });
});
