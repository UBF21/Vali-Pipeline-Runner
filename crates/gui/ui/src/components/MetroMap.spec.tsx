// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Stage } from "@/lib/run";

import { MetroMap } from "./MetroMap";

const stages: Stage[] = [
  { name: "calidad", dependsOn: [], status: "passed", seconds: 89, steps: [] },
  { name: "publicar", dependsOn: ["calidad"], status: "waiting", steps: [] },
];

describe("MetroMap", () => {
  afterEach(cleanup);

  it("enseña cada stage con su estado y deja elegirlo", () => {
    const select = vi.fn();

    render(<MetroMap stages={stages} selected={null} now={0} onSelect={select} />);
    fireEvent.click(screen.getByRole("button", { name: "publicar: espera" }));

    expect(screen.getByRole("button", { name: "calidad: correcto" })).toBeTruthy();
    expect(screen.getByText("1:29")).toBeTruthy();
    expect(select).toHaveBeenCalledWith("publicar");
  });
});
