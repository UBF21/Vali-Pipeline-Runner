// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import type { useRun } from "@/lib/useRun";

import { DeployProgress } from "./DeployProgress";

const deploy = {
  busy: false,
  status: "Falló",
  run: {
    stages: [{ name: "publicar", dependsOn: [], status: "failed", steps: [{ name: "Subir", lines: ["no se llegó al servidor"] }] }],
    notices: ["el CI no está en modo local"],
  },
} as unknown as ReturnType<typeof useRun>;

describe("DeployProgress", () => {
  afterEach(cleanup);

  it("dice en qué stage falló y por qué", () => {
    render(<DeployProgress deploy={deploy} />);

    expect(screen.getByText("Falló")).toBeTruthy();
    expect(screen.getByText(/no se llegó al servidor/).textContent).toContain("modo local");
  });
});
