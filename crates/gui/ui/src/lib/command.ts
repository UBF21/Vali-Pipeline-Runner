/** El mismo despliegue desde una terminal, para copiar y pegar. */

import type { EnvironmentView } from "./bridge";

/** El spec es del repo y no está validado aquí: solo pasan nombres que la terminal lee como texto. */
const NAME = /^[A-Za-z0-9][\w.-]*$/;
/** Dentro de comillas dobles, esto todavía se interpreta en alguna terminal. */
const UNSAFE_PATH = /["$`%!\r\n“-„]|\\$/;

export function command(action: "deploy" | "rollback", path: string, environment: EnvironmentView): string | null {
  const { name } = environment;
  if (!NAME.test(name) || UNSAFE_PATH.test(path)) return null;
  const confirm = environment.protected ? ` --confirm ${name}` : "";
  return `vali-pipeline ${action} --repo "${path}" --environment ${name}${confirm}`;
}
