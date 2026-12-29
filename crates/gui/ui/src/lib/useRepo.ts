import { useEffect, useState } from "react";

import type { Usual } from "@/components/RightNow";

import type { Bridge, Overview, RunView } from "./bridge";

async function usualTimes(bridge: Bridge, path: string, runs: RunView[]): Promise<Usual> {
  const last = runs.find((run) => run.result === "correcta");
  if (!last) return {};
  const stages = await bridge.runLog(path, last.id);
  return Object.fromEntries(stages.map((s) => [s.name, s.seconds]));
}

/** El historial del repo abierto y lo que suele tardar cada stage. */
function useHistory(bridge: Bridge, onError: (error: string) => void) {
  const [runs, setRuns] = useState<RunView[]>([]);
  const [usual, setUsual] = useState<Usual>({});

  const refresh = async (repo: string) => {
    try {
      const listed = await bridge.listRuns(repo);
      setRuns(listed);
      setUsual(await usualTimes(bridge, repo, listed));
    } catch (e) {
      onError(String(e));
    }
  };
  return { runs, usual, refresh };
}

export function useRepo(bridge: Bridge) {
  const [path, setPath] = useState("");
  const [overview, setOverview] = useState<Overview | null>(null);
  const [error, setError] = useState("");
  const { runs, usual, refresh } = useHistory(bridge, setError);
  const open = async (repo: string) => {
    setError("");
    try {
      setOverview(await bridge.openRepo(repo));
      setPath(repo);
      await refresh(repo);
    } catch (e) {
      setOverview(null);
      setError(String(e));
    }
  };
  const pick = async () => {
    const picked = await bridge.pickRepo();
    if (picked) await open(picked);
  };

  useEffect(() => {
    void bridge.initialRepo().then(async (initial) => {
      if (initial) await open(initial);
    });
    // Solo al arrancar: es la carpeta dada al abrir la aplicación
  }, [bridge]);

  return { path, overview, runs, usual, error, open, pick, refresh };
}
