// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { demo } from "@/lib/demo";

import { RunChart } from "./RunChart";

describe("RunChart", () => {
  afterEach(cleanup);

  it("dibuja de la más antigua a la más reciente", async () => {
    render(<RunChart runs={await demo.listRuns("repo")} current={2} onOpen={() => {}} />);

    expect(screen.getAllByRole("button").map((b) => b.textContent)).toEqual(["#1", "#2"]);
  });
});
