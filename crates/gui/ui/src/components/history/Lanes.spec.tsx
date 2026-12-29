// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { demo } from "@/lib/demo";
import { timeline } from "@/lib/history";

import { Lanes } from "./Lanes";

describe("Lanes", () => {
  afterEach(cleanup);

  it("dice cuándo corrió cada stage y deja pedir su salida", async () => {
    const pick = vi.fn();
    render(<Lanes lanes={timeline(await demo.runLog("repo", 2))} onPick={pick} />);

    fireEvent.click(screen.getByTitle("publicar: de 2:39 a 2:59. Ver su salida"));

    expect(pick).toHaveBeenCalledWith("publicar");
  });
});
