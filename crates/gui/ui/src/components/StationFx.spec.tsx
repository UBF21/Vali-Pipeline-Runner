// @vitest-environment jsdom
import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { LitTrack, Running, veil } from "./StationFx";

describe("StationFx", () => {
  afterEach(cleanup);

  it("saca los tonos del mismo color", () => {
    expect(veil("red", 10)).toBe("color-mix(in srgb, red 10%, transparent)");
  });

  it("una vía en marcha lleva además la estela que la recorre", () => {
    const paths = (running: boolean) =>
      render(
        <svg>
          <LitTrack path="M 0 0 H 10" color="red" running={running} />
        </svg>,
      ).container.querySelectorAll("path").length;

    expect([paths(false), paths(true)]).toEqual([2, 6]);
  });

  it("los adornos de la estación no se anuncian al lector de pantalla", () => {
    const { container } = render(<Running color="red" />);

    expect(container.querySelector("[aria-hidden]")).toBeTruthy();
  });
});
