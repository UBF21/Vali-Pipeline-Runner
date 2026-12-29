// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { demo } from "@/lib/demo";

import { History } from "./History";

const open = async () => render(<History bridge={demo} path="repo" runs={await demo.listRuns("repo")} />);

describe("History", () => {
  afterEach(cleanup);

  it("enseña la última corrida con su recorrido y lo que cambió", async () => {
    await open();

    expect(await screen.findByText("Recorrido")).toBeTruthy();
    expect(await screen.findByText("src/notas.js")).toBeTruthy();
    expect(screen.getByText("Frente a la #1")).toBeTruthy();
  });

  it("filtra por autor y colapsada no deja elementos en la lista", async () => {
    await open();

    fireEvent.change(screen.getByLabelText("Buscar commit o autor"), { target: { value: "lía" } });
    expect(screen.getByText("1 corridas")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Colapsar la lista" }));

    expect(screen.queryByText("1 corridas")).toBeNull();
    expect(screen.queryByText("Antes")).toBeNull();
  });
});
