// @vitest-environment jsdom
import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { LitTrack, Running, tone, volume } from "./StationFx";

describe("StationFx", () => {
  afterEach(cleanup);

  it("saca los subtonos del mismo color", () => {
    expect(tone.light("red")).toContain("red 62%, white");
    expect(volume("red")).toContain(tone.deep("red"));
  });

  it("una vía en marcha lleva además el destello y los puntos", () => {
    const paths = (running: boolean) =>
      render(
        <svg>
          <LitTrack path="M 0 0 H 10" color="red" running={running} />
        </svg>,
      ).container.querySelectorAll("path").length;

    expect([paths(false), paths(true)]).toEqual([3, 5]);
  });

  it("los adornos de la estación no se anuncian al lector de pantalla", () => {
    const { container } = render(<Running color="red" />);

    expect(container.querySelector("[aria-hidden]")).toBeTruthy();
  });
});
