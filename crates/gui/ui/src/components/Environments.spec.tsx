// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { demo } from "@/lib/demo";

import { Environments } from "./Environments";

describe("Environments", () => {
  afterEach(cleanup);

  it("da el comando en lugar de ejecutarlo, con confirmación en los protegidos", async () => {
    render(<Environments bridge={demo} path="C:/demo" />);

    expect(await screen.findByText('vali-pipeline deploy --repo "C:/demo" --environment dev')).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /prod/ }));

    expect(screen.getByText('vali-pipeline deploy --repo "C:/demo" --environment prod --confirm prod')).toBeTruthy();
    expect(screen.getByText("No hay una versión anterior registrada.")).toBeTruthy();
  });

  it("sin ambientes lo dice", async () => {
    render(<Environments bridge={{ ...demo, listEnvironments: async () => [] }} path="x" />);

    expect(await screen.findByText("El spec no declara ambientes.")).toBeTruthy();
  });
});
