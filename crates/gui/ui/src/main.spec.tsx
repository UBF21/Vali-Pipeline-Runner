// @vitest-environment jsdom
import { screen, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";

describe("main", () => {
  // Importa la aplicación entera: la primera vez puede pasar de los 5 s por defecto
  it("monta la aplicación en #root", { timeout: 20_000 }, async () => {
    document.body.innerHTML = '<div id="root"></div>';

    await import("./main");

    await waitFor(() => expect(screen.getByText("demo-api", { exact: false })).toBeTruthy());
  });
});
