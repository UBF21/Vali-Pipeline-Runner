import { describe, expect, it } from "vitest";

import type { EnvironmentView } from "./bridge";
import { command } from "./command";

const environment = (name: string, protect = false) => ({ name, protected: protect }) as EnvironmentView;

describe("command", () => {
  it("escribe el despliegue, con confirmación si está protegido", () => {
    expect(command("deploy", "C:/mi repo", environment("prod", true))).toBe(
      'vali-pipeline deploy --repo "C:/mi repo" --environment prod --confirm prod',
    );
  });

  it("no ofrece nada que la terminal pudiera ejecutar", () => {
    expect(command("deploy", "C:/r", environment("dev;curl x|sh"))).toBeNull();
    expect(command("deploy", "C:/r", environment("-x"))).toBeNull();
    expect(command("rollback", "C:/$(calc)", environment("dev"))).toBeNull();
    // PowerShell trata las comillas tipográficas como comillas
    expect(command("deploy", "C:/x”;calc;“", environment("dev"))).toBeNull();
    expect(command("deploy", "D:\\", environment("dev"))).toBeNull();
  });
});
