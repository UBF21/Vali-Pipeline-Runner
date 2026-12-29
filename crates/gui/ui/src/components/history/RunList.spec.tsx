// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { demo } from "@/lib/demo";

import { RunList } from "./RunList";

describe("RunList", () => {
  afterEach(cleanup);

  it("agrupa por día y avisa de la corrida elegida", async () => {
    const open = vi.fn();
    const { container } = render(<RunList runs={await demo.listRuns("repo")} current={2} onOpen={open} />);

    fireEvent.click(screen.getByText("primer test"));

    expect(open).toHaveBeenCalledWith(1);
    expect(container.querySelector("ul > div")).toBeNull();
  });
});
