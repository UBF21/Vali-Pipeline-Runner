// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import type { Stage } from "@/lib/run";

import { RightNow } from "./RightNow";

const stage = (name: string, status: Stage["status"]): Stage => ({ name, dependsOn: [], status, startedAt: 0, steps: [] });
const noop = () => {};

describe("RightNow", () => {
  afterEach(cleanup);

  it("compara lo que corre con lo que suele tardar", () => {
    const stages = [stage("imagen", "running"), stage("publicar", "waiting")];

    render(<RightNow stages={stages} usual={{ imagen: 70 }} now={5000} onSelect={noop} />);

    expect(screen.getByText("suele tardar 1:10")).toBeTruthy();
    expect(screen.getByText("publicar")).toBeTruthy();
  });

  it("sin nada en marcha no se muestra", () => {
    const { container } = render(<RightNow stages={[stage("imagen", "passed")]} usual={{}} now={0} onSelect={noop} />);

    expect(container.innerHTML).toBe("");
  });
});
