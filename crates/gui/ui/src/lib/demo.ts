/** Un repo de mentira para ver la interfaz en el navegador mientras se desarrolla. */
import type { Bridge, RunMessage } from "./bridge";

const stages = [
  { name: "revision-estatica", dependsOn: [] },
  { name: "calidad", dependsOn: [] },
  { name: "integracion", dependsOn: [] },
  { name: "imagen", dependsOn: [] },
  { name: "publicar", dependsOn: ["revision-estatica", "calidad", "integracion", "imagen"] },
];

const start = (stage: string, step: string) => [
  { type: "stageStarted", stage },
  { type: "stepStarted", stage, step },
];
const out = (stage: string, line: string) => ({ type: "output", stage, line });
const end = (stage: string, status: string, seconds: number) => [
  { type: "stepFinished", stage, step: "", ok: status === "passed", seconds },
  { type: "stageFinished", stage, status, seconds },
];

// Cada grupo llega con medio segundo de diferencia
const script: object[][] = [
  [{ type: "plan", stages, omitted: [] }],
  [...start("revision-estatica", "Secretos"), ...start("calidad", "Tests")],
  [out("revision-estatica", "sin secretos"), out("calidad", "✔ acepta una nota normal")],
  [...end("revision-estatica", "passed", 58), ...start("integracion", "Tests de integración")],
  [...end("calidad", "passed", 89), ...start("imagen", "BuildImage")],
  [out("integracion", "✔ crea una nota y la devuelve"), out("imagen", "#7 [4/6] RUN npm ci --omit=dev")],
  [out("integracion", "● rechaza una nota repetida")],
];

let timer: ReturnType<typeof setInterval> | undefined;
let listener: ((message: RunMessage) => void) | undefined;

function play(onMessage: (message: RunMessage) => void) {
  listener = onMessage;
  let next = 0;
  timer = setInterval(() => {
    const group = script[next++];
    if (!group) return clearInterval(timer);
    for (const event of group) onMessage({ kind: "line", text: JSON.stringify(event) });
  }, 500);
}

const commit = (id: string, subject: string, author: string) => ({ commit: id, subject, author, at: 1_798_400_000 });
const waiting = ["valida notas repetidas", "reconecta a Postgres", "ruta de salud", "índice único", "notas en Postgres", "imagen base nueva"];

export const demo: Bridge = {
  startDeploy: async (_, __, onMessage) => play(onMessage),
  runReach: async () => [
    { name: "dev", reached: true },
    { name: "prod", reached: false },
  ],
  listEnvironments: async () => [
    {
      name: "dev",
      branch: "main",
      protected: false,
      kind: "AWS ECS",
      place: "us-east-1",
      current: commit("91be04d", "ruta de salud", "Ana Ruiz"),
      previous: commit("7a10c3f", "notas en Postgres", "Lía Paz"),
      pending: waiting.map((subject, i) => commit(`4f2c9a${i}`, subject, i % 2 ? "Juan Mora" : "Ana Ruiz")),
      compared: true,
      problem: null,
      steps: ["calidad", "publicar", "infraestructura", "migrar", "desplegar", "prueba de humo", "avisar", "etiquetar", "limpiar"],
    },
    { name: "prod", branch: "main", protected: true, kind: "AWS ECS", place: "us-east-1", current: null, previous: null, pending: [], compared: true, problem: null, steps: ["calidad", "desplegar"] },
  ],
  initialRepo: async () => "C:/demo/demo-api",
  pickRepo: async () => "C:/demo/demo-api",
  openRepo: async () => ({
    name: "demo-api",
    valid: true,
    findings: [],
    stages: stages.map((s) => ({ ...s, events: ["pullRequest", "push", "manual"], access: "none" })),
  }),
  listRuns: async () => [
    { id: 2, started_at: 1_798_400_000, commit: "b81e0d2", event: "Push", result: "correcta", seconds: 179, subject: "reconecta a Postgres", author: "Juan Mora" },
    { id: 1, started_at: 1_798_300_000, commit: "7a10c3f", event: "Push", result: "falló", seconds: 96, subject: "primer test", author: "Lía Paz" },
  ],
  runLog: async (_, run) =>
    stages.map((s, i) => ({
      name: s.name,
      depends_on: s.dependsOn,
      offset: [0, 0, 58, 89, 159][i] ?? 0,
      status: run === 1 && i === 1 ? "falló" : "correcto",
      seconds: ([58, 89, 63, 70, 20][i] ?? 10) + (run === 1 ? 6 : 0),
      log: "── Tests\n✔ acepta una nota normal\n3 pruebas, 0 fallos",
    })),
  runFiles: async () => [
    { path: "src/notas.js", added: 34, removed: 6 },
    { path: "test/unit.test.js", added: 12, removed: 0 },
  ],
  startRun: async (_, __, onMessage) => play(onMessage),
  cancelRun: async () => {
    clearInterval(timer);
    listener?.({ kind: "finished", code: 130 });
  },
};
