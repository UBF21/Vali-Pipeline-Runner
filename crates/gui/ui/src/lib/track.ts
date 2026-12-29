/** El trayecto de un despliegue nunca ocupa más de siete posiciones. */

export const SLOTS = 7;

export interface Slot {
  name: string;
  /** Solo en la estación que agrupa: lo que lleva dentro. */
  items?: string[];
}

export function slots(steps: string[]): Slot[] {
  if (steps.length <= SLOTS) return steps.map((name) => ({ name }));
  const rest = steps.slice(SLOTS - 1);
  return [...steps.slice(0, SLOTS - 1).map((name) => ({ name })), { name: `${rest.length} pasos más`, items: rest }];
}
