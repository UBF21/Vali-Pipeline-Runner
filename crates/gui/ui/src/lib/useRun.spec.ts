// @vitest-environment jsdom
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import type { Bridge, RunMessage } from "./bridge";
import { demo } from "./demo";
import { outcome, useRun } from "./useRun";

describe("useRun", () => {
  afterEach(cleanup);

  it("arma la corrida con las líneas y termina según el código", async () => {
    let send: (m: RunMessage) => void = () => {};
    const bridge: Bridge = { ...demo, startRun: async (_, __, onMessage) => void (send = onMessage) };
    const { result } = renderHook(() => useRun(bridge));

    await act(() => result.current.start("repo", "push"));
    act(() => send({ kind: "line", text: '{"type":"plan","stages":[{"name":"a","dependsOn":[]}]}' }));
    await waitFor(() => expect(result.current.run.stages).toHaveLength(1));
    act(() => send({ kind: "finished", code: 1 }));

    expect([result.current.state, result.current.status]).toEqual(["done", "Falló"]);
  });

  it("si no puede arrancar, dice por qué y queda libre", async () => {
    const bridge: Bridge = { ...demo, startRun: async () => Promise.reject("no está la CLI") };
    const { result } = renderHook(() => useRun(bridge));

    await act(() => result.current.start("repo", "push"));

    expect([result.current.busy, result.current.status]).toEqual([false, "no está la CLI"]);
  });

  it("nombra los códigos de salida", () => {
    expect([0, 130, 4].map(outcome)).toEqual(["Correcta", "Cancelada", "No se ejecutó (código 4)"]);
  });
});
