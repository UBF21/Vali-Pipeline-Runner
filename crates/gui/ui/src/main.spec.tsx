// @vitest-environment jsdom
import { screen, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";

describe("main", () => {
  it("monta la aplicación en #root", async () => {
    document.body.innerHTML = '<div id="root"></div>';

    await import("./main");

    await waitFor(() => expect(screen.getByText("demo-api", { exact: false })).toBeTruthy());
  });
});
