// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { demo } from "@/lib/demo";

import { Environments } from "./Environments";

describe("Environments", () => {
  afterEach(cleanup);

  it("da el comando en lugar de ejecutarlo, con confirmación en los protegidos", async () => {
    render(<Environments bridge={demo} path="C:/demo" onBusy={() => {}} />);

    expect(await screen.findByText('vali-pipeline deploy --repo "C:/demo" --environment dev')).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /prod/ }));

    expect(screen.getByText('vali-pipeline deploy --repo "C:/demo" --environment prod --confirm prod')).toBeTruthy();
    expect(screen.getByText("No hay una versión anterior registrada.")).toBeTruthy();
  });

  it("en un ambiente protegido no despliega hasta que se escribe su nombre", async () => {
    const startDeploy = vi.fn(async () => {});
    render(<Environments bridge={{ ...demo, startDeploy }} path="C:/demo" onBusy={() => {}} />);
    fireEvent.click(await screen.findByRole("button", { name: /prod/ }));

    fireEvent.click(screen.getByRole("button", { name: "Llevar a prod" }));
    const yes = screen.getByRole("button", { name: "Sí, llevar a prod" });
    expect(yes.hasAttribute("disabled")).toBe(true);
    fireEvent.change(screen.getByLabelText("Escribe prod para confirmar"), { target: { value: "prod" } });
    fireEvent.click(yes);

    expect(startDeploy).toHaveBeenCalledWith("C:/demo", { action: "deploy", environment: "prod", confirm: "prod" }, expect.any(Function));
  });

  it("sin ambientes lo dice", async () => {
    render(<Environments bridge={{ ...demo, listEnvironments: async () => [] }} path="x" onBusy={() => {}} />);

    expect(await screen.findByText("El spec no declara ambientes.")).toBeTruthy();
  });
});
