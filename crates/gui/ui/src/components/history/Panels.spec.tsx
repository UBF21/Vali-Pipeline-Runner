// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { Comparison, Files } from "./Panels";

describe("Panels", () => {
  afterEach(cleanup);

  it("dice cuánto cambió cada stage", () => {
    render(<Comparison changes={[{ name: "calidad", was: 100, now: 80 }]} previous={10} />);

    expect(screen.getByText("Frente a la #10")).toBeTruthy();
    expect(screen.getByText("−20 s")).toBeTruthy();
  });

  it("avisa si no pudo leer el commit y resume los archivos que no caben", () => {
    const files = Array.from({ length: 11 }, (_, i) => ({ path: `f${i}`, added: 1, removed: 0 }));

    const { rerender } = render(<Files files={[]} />);
    expect(screen.getByText("No se pudo leer el commit.")).toBeTruthy();
    rerender(<Files files={files} />);

    expect(screen.getByText("y 3 archivos más")).toBeTruthy();
  });
});
