// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Stage } from "@/lib/run";

import { FoldedMap } from "./FoldedMap";

const stages: Stage[] = Array.from({ length: 12 }, (_, i) => ({ name: `s${i}`, dependsOn: [], status: "passed", steps: [] }));

describe("FoldedMap", () => {
  afterEach(cleanup);

  it("pliega los terminados y los abre al tocar el grupo", () => {
    const select = vi.fn();
    render(<FoldedMap stages={stages} selected={null} now={0} onSelect={select} />);

    expect(screen.queryByRole("button", { name: "s0: correcto" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "12 terminados: correcto" }));

    expect(screen.getByRole("button", { name: "s0: correcto" })).toBeTruthy();
    expect(select).not.toHaveBeenCalled();
  });
});
