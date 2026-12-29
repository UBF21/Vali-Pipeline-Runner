// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Stage } from "@/lib/run";

import { Console } from "./Console";

const stages: Stage[] = [
  { name: "calidad", dependsOn: [], status: "passed", steps: [{ name: "Tests", lines: ["uno ok", "dos falla"], seconds: 2 }] },
];
const props = { stages, selected: "calidad", notices: [], onSelect: () => {} };

describe("Console", () => {
  afterEach(cleanup);

  it("cerrada solo deja su botón", () => {
    const toggle = vi.fn();

    render(<Console {...props} open={false} onToggle={toggle} />);
    fireEvent.click(screen.getByRole("button", { name: "Abrir consola" }));

    expect(screen.getAllByRole("button")).toHaveLength(1);
    expect(toggle).toHaveBeenCalled();
  });

  it("abierta filtra la salida al buscar", () => {
    render(<Console {...props} open onToggle={() => {}} />);

    fireEvent.change(screen.getByLabelText("Buscar en la salida"), { target: { value: "falla" } });

    expect(screen.getByText("dos falla")).toBeTruthy();
    expect(screen.queryByText(/uno ok/)).toBeNull();
  });
});
