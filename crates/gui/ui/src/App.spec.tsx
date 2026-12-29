// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { App } from "./App";
import type { Bridge } from "./lib/bridge";
import { demo } from "./lib/demo";

describe("App", () => {
  afterEach(cleanup);

  it("abre el repo y mientras corre no deja cambiarlo", async () => {
    const bridge: Bridge = { ...demo, startRun: async () => {} };
    render(<App bridge={bridge} />);

    fireEvent.click(await screen.findByRole("button", { name: /^Correr/ }));

    await waitFor(() => expect(screen.getByRole("button", { name: /Cambiar/ }).hasAttribute("disabled")).toBe(true));
    expect(screen.getByRole("button", { name: /Cancelar corrida/ })).toBeTruthy();
  });
});
