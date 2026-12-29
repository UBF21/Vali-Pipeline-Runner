// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { demo } from "@/lib/demo";

import { Line } from "./Line";

describe("Line", () => {
  afterEach(cleanup);

  it("cuenta los commits que no caben y deja elegir el ambiente", async () => {
    const select = vi.fn();
    render(<Line environments={await demo.listEnvironments("repo")} selected={0} onSelect={select} />);

    fireEvent.click(screen.getByRole("button", { name: /prod/ }));

    expect(select).toHaveBeenCalledWith(1);
    expect(screen.getByText("+2")).toBeTruthy();
    expect(screen.getByText("sin desplegar")).toBeTruthy();
  });
});
