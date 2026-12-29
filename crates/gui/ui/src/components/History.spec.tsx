// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { demo } from "@/lib/demo";

import { History } from "./History";

describe("History", () => {
  afterEach(cleanup);

  it("enseña la última corrida y colapsada no deja elementos en la lista", async () => {
    render(<History bridge={demo} path="repo" runs={await demo.listRuns("repo")} />);

    expect(await screen.findByText("publicar")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Colapsar la lista" }));

    expect(screen.queryByText("b81e0d2")).toBeNull();
  });
});
