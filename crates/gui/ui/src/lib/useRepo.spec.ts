// @vitest-environment jsdom
import { cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import type { Bridge } from "./bridge";
import { demo } from "./demo";
import { useRepo } from "./useRepo";

describe("useRepo", () => {
  afterEach(cleanup);

  it("abre la carpeta inicial y saca los tiempos de la última corrida correcta", async () => {
    const { result } = renderHook(() => useRepo(demo));

    await waitFor(() => expect(result.current.usual.calidad).toBe(89));
    expect(result.current.overview?.name).toBe("demo-api");
    expect(result.current.runs).toHaveLength(2);
  });

  it("si la carpeta no sirve, dice por qué", async () => {
    const bridge: Bridge = { ...demo, openRepo: async () => Promise.reject("no se pudo leer spec.json") };
    const { result } = renderHook(() => useRepo(bridge));

    await waitFor(() => expect(result.current.error).toBe("no se pudo leer spec.json"));
    expect(result.current.overview).toBeNull();
  });
});
