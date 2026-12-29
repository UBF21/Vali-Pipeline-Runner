/** Las órdenes de la ventana (crates/gui/src/main.rs). En el navegador, en desarrollo, responde un doble. */
import { Channel, invoke } from "@tauri-apps/api/core";

export interface Overview {
  name: string;
  valid: boolean;
  findings: { level: "error" | "warning"; text: string }[];
  stages: { name: string; dependsOn: string[]; events: string[]; access: string }[];
}

export interface RunView {
  id: number;
  started_at: number;
  commit: string;
  event: string;
  result: "correcta" | "falló" | "cancelada";
  seconds: number;
  subject: string;
  author: string;
}

export interface FileChange {
  path: string;
  added: number;
  removed: number;
}

export interface StageLog {
  name: string;
  status: string;
  seconds: number;
  log: string;
  offset: number | null;
  depends_on: string[];
}

export interface Commit {
  commit: string;
  subject: string;
  author: string;
  at: number;
}

export interface EnvironmentView {
  name: string;
  branch: string;
  protected: boolean;
  kind: string;
  place: string;
  current: Commit | null;
  previous: Commit | null;
  pending: Commit[];
  steps: string[];
}

export interface Reach {
  name: string;
  reached: boolean;
}

export type RunMessage = { kind: "line"; text: string } | { kind: "finished"; code: number | null };

export interface Bridge {
  initialRepo(): Promise<string | null>;
  pickRepo(): Promise<string | null>;
  openRepo(path: string): Promise<Overview>;
  listRuns(path: string): Promise<RunView[]>;
  runLog(path: string, run: number): Promise<StageLog[]>;
  runFiles(path: string, commit: string): Promise<FileChange[]>;
  listEnvironments(path: string): Promise<EnvironmentView[]>;
  runReach(path: string, commit: string): Promise<Reach[]>;
  startRun(path: string, event: string, onMessage: (message: RunMessage) => void): Promise<void>;
  cancelRun(): Promise<void>;
}

const tauri: Bridge = {
  initialRepo: () => invoke("initial_repo"),
  pickRepo: () => invoke("pick_repo"),
  openRepo: (path) => invoke("open_repo", { path }),
  listRuns: (path) => invoke("list_runs", { path }),
  runLog: (path, run) => invoke("run_log", { path, run }),
  runFiles: (path, commit) => invoke("run_files", { path, commit }),
  listEnvironments: (path) => invoke("list_environments", { path }),
  runReach: (path, commit) => invoke("run_reach", { path, commit }),
  startRun: (path, event, onMessage) => {
    const channel = new Channel<RunMessage>();
    channel.onmessage = onMessage;
    return invoke("start_run", { path, event, onMessage: channel });
  },
  cancelRun: () => invoke("cancel_run"),
};

export async function loadBridge(): Promise<Bridge> {
  // El doble no entra en la aplicación construida: la condición es falsa al compilar
  if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) return (await import("./demo")).demo;
  return tauri;
}
