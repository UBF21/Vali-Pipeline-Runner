// @vitest-environment jsdom
import { describe, expect, it } from "vitest";

import { loadBridge } from "./bridge";
import { demo } from "./demo";

describe("loadBridge", () => {
  it("en desarrollo y fuera de Tauri usa el doble", async () => {
    expect(await loadBridge()).toBe(demo);
  });
});
