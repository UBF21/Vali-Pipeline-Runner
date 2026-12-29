import { Box, Database, FlaskConical, ShieldCheck } from "lucide-react";
import { describe, expect, it } from "vitest";

import { clock, stageIcon } from "./status";

describe("status", () => {
  it("elige el icono por el nombre del stage", () => {
    expect(stageIcon("revision-estatica")).toBe(ShieldCheck);
    expect(stageIcon("Tests-de-integracion")).toBe(Database);
    expect(stageIcon("calidad")).toBe(FlaskConical);
    expect(stageIcon("otra-cosa")).toBe(Box);
  });

  it("escribe los segundos como minutos", () => {
    expect([clock(0), clock(65.9), clock(-3)]).toEqual(["0:00", "1:05", "0:00"]);
  });
});
