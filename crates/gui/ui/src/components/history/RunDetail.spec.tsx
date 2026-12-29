// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { demo } from "@/lib/demo";

import { RunDetail } from "./RunDetail";

describe("RunDetail", () => {
  afterEach(cleanup);

  it("de una corrida fallida enseña la salida del stage que falló", async () => {
    const runs = await demo.listRuns("repo");

    render(<RunDetail bridge={demo} path="repo" runs={runs} run={runs[1]!} />);

    expect(await screen.findByLabelText("Salida de calidad")).toBeTruthy();
    expect(screen.getByText("Sin corrida anterior")).toBeTruthy();
  });

  it("si no puede leer el historial, dice por qué", async () => {
    const runs = await demo.listRuns("repo");
    const bridge = { ...demo, runLog: async () => Promise.reject("base dañada") };

    render(<RunDetail bridge={bridge} path="repo" runs={runs} run={runs[0]!} />);

    expect((await screen.findByRole("alert")).textContent).toBe("base dañada");
  });
});
