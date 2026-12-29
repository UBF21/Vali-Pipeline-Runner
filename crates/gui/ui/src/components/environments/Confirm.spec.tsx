// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { EnvironmentView } from "@/lib/bridge";

import { Confirm } from "./Confirm";

const environment = { name: "dev", protected: false } as EnvironmentView;

describe("Confirm", () => {
  afterEach(cleanup);

  it("pide un segundo clic y deja echarse atrás", () => {
    const confirm = vi.fn();
    render(<Confirm label="Llevar a dev" environment={environment} busy={false} onConfirm={confirm} />);

    fireEvent.click(screen.getByRole("button", { name: "Llevar a dev" }));
    expect(confirm).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "No" }));
    fireEvent.click(screen.getByRole("button", { name: "Llevar a dev" }));
    fireEvent.click(screen.getByRole("button", { name: "Sí, llevar a dev" }));

    expect(confirm).toHaveBeenCalledExactlyOnceWith(null);
  });
});
