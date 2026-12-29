import { describe, expect, it } from "vitest";

import { entrance } from "./entrance";

describe("entrance", () => {
  it("da un movimiento propio a avisos, tiempo agotado y omitidos, y el común al resto", () => {
    const own = (["reported", "timedOut", "skipped"] as const).map((s) => entrance(s));

    expect(new Set(own.map((e) => JSON.stringify(e))).size).toBe(3);
    expect(entrance("passed")).toBe(entrance("failed"));
  });
});
