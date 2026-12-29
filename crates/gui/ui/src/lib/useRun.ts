import { useEffect, useRef, useState } from "react";

import type { Bridge, RunMessage } from "./bridge";
import { applyLines, emptyRun, type Run } from "./run";

export type RunState = "idle" | "running" | "cancelling" | "done";

export function outcome(code: number | null): string {
  if (code === 0) return "Correcta";
  if (code === 1) return "Falló";
  if (code === 130) return "Cancelada";
  return `No se ejecutó (código ${code})`;
}

/** Junta las líneas y las aplica una vez por cuadro: miles seguidas no deben congelar la ventana. */
function useLines() {
  const [run, setRun] = useState<Run>(emptyRun);
  const pending = useRef<string[]>([]);
  const frame = useRef(0);
  const flush = () => {
    frame.current = 0;
    const lines = pending.current;
    pending.current = [];
    setRun((current) => applyLines(current, lines, Date.now()));
  };
  const add = (line: string) => {
    pending.current.push(line);
    frame.current ||= requestAnimationFrame(flush);
  };
  const clear = () => {
    pending.current = [];
    setRun(emptyRun);
  };
  return { run, add, clear };
}

function useClock(ticking: boolean): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!ticking) return;
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [ticking]);
  return now;
}

/** Cuándo empezó y terminó, y en qué quedó. */
function useProgress() {
  const [state, setState] = useState<RunState>("idle");
  const [status, setStatus] = useState("");
  const [startedAt, setStartedAt] = useState(0);
  const [endedAt, setEndedAt] = useState(0);
  const busy = state === "running" || state === "cancelling";
  const now = useClock(busy);
  const elapsed = startedAt ? ((busy ? Math.max(now, startedAt) : endedAt) - startedAt) / 1000 : 0;
  const begin = () => {
    setState("running");
    setStatus("");
    setStartedAt(Date.now());
  };
  const end = (next: RunState, text: string) => {
    setState(next);
    setStatus(text);
    setEndedAt(Date.now());
  };
  return { state, status, busy, now: Math.max(now, startedAt), elapsed, begin, end, setState };
}

export function useRun(bridge: Bridge) {
  const { run, add, clear } = useLines();
  const progress = useProgress();
  const cancelled = useRef(false);
  const receive = (message: RunMessage) => {
    if (message.kind === "line") return add(message.text);
    add(JSON.stringify({ type: "exited" }));
    progress.end("done", outcome(message.code));
  };
  /** Arranca cualquier cosa que la CLI cuente como eventos. */
  const launch = async (begin: (onMessage: (message: RunMessage) => void) => Promise<void>) => {
    clear();
    cancelled.current = false;
    progress.begin();
    try {
      await begin(receive);
      // Se pidió cancelar antes de que hubiera algo que cancelar
      if (cancelled.current) await bridge.cancelRun();
    } catch (error) {
      progress.end("idle", String(error));
    }
  };
  const start = (path: string, event: string) => launch((onMessage) => bridge.startRun(path, event, onMessage));
  const cancel = () => {
    cancelled.current = true;
    progress.setState("cancelling");
    void bridge.cancelRun();
  };
  const reset = () => {
    clear();
    progress.end("idle", "");
  };
  return { ...progress, run, start, launch, cancel, reset };
}
