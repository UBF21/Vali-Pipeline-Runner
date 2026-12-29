// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { Trip } from "./Trip";

describe("Trip", () => {
  afterEach(cleanup);

  it("la estación agrupada enseña lo que lleva dentro", () => {
    render(<Trip steps={Array.from({ length: 9 }, (_, i) => `paso${i + 1}`)} />);

    expect(screen.queryByText("paso9")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "3 pasos más" }));

    expect(screen.getByText("paso9")).toBeTruthy();
  });

  it("sin pasos lo dice", () => {
    render(<Trip steps={[]} />);

    expect(screen.getByText("Este ambiente no tiene nada que desplegar.")).toBeTruthy();
  });
});
