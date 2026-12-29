// @vitest-environment jsdom
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { demo } from "@/lib/demo";

import { ReachLine } from "./ReachLine";

describe("ReachLine", () => {
  afterEach(cleanup);

  it("dice a qué ambientes llegó", async () => {
    render(<ReachLine bridge={demo} path="repo" commit="abc" />);

    expect(await screen.findByText("dev")).toBeTruthy();
    expect(screen.getByText("no ha llegado")).toBeTruthy();
  });

  it("sin datos no se muestra", async () => {
    const bridge = { ...demo, runReach: async () => Promise.reject("sin spec") };

    const { container } = render(<ReachLine bridge={bridge} path="repo" commit="abc" />);

    await waitFor(() => expect(container.innerHTML).toBe(""));
  });
});
