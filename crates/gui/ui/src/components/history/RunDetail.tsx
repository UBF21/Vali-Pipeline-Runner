import { useEffect, useState } from "react";

import type { Bridge, FileChange, RunView, StageLog } from "@/lib/bridge";
import { compare, median, previousOf, timeline } from "@/lib/history";

import { Lanes } from "./Lanes";
import { ReachLine } from "./ReachLine";
import { Comparison, Facts, Files } from "./Panels";
import { RESULT, title } from "./RunList";

interface Loaded {
  stages: StageLog[];
  before: StageLog[];
  files: FileChange[];
  error: string;
}

const EMPTY: Loaded = { stages: [], before: [], files: [], error: "" };

function useDetail(bridge: Bridge, path: string, run: RunView, previous?: RunView): Loaded {
  const [loaded, setLoaded] = useState(EMPTY);
  useEffect(() => {
    let stale = false;
    Promise.all([
      bridge.runLog(path, run.id),
      previous ? bridge.runLog(path, previous.id) : Promise.resolve([]),
      bridge.runFiles(path, run.commit),
    ]).then(
      ([stages, before, files]) => !stale && setLoaded({ stages, before, files, error: "" }),
      (e) => !stale && setLoaded({ ...EMPTY, error: String(e) }),
    );
    // Si se elige otra antes de que llegue, esta respuesta ya no vale
    return () => void (stale = true);
  }, [bridge, path, run.id, run.commit, previous?.id]);
  return loaded;
}

function Head({ run }: { run: RunView }) {
  const { color } = RESULT[run.result];
  return (
    <header className="border-b border-border px-8 py-3">
      <div className="flex items-center gap-3">
        <h2 className="m-0 truncate font-display text-2xl font-extrabold">{title(run)}</h2>
        <span className="rounded-full px-3 py-0.5 text-xs font-bold" style={{ color, background: `color-mix(in srgb, ${color} 12%, transparent)` }}>{run.result}</span>
      </div>
      <p className="m-0 mt-1 flex gap-4 text-muted-foreground">
        <span>#{run.id}</span>
        <span className="font-mono">{run.commit}</span>
        <span>{run.event}</span>
        <span>{new Date(run.started_at * 1000).toLocaleString()}</span>
      </p>
    </header>
  );
}

function Output({ stage }: { stage: StageLog }) {
  return (
    <section aria-label={`Salida de ${stage.name}`} className="bg-[#0e0f14] px-8 py-4 text-[#e8e8ee]">
      <h3 className="m-0 mb-2 text-sm font-bold">{stage.name}</h3>
      <pre className="m-0 font-mono text-xs whitespace-pre-wrap">{stage.log || "Sin salida."}</pre>
    </section>
  );
}

interface Props {
  bridge: Bridge;
  path: string;
  runs: RunView[];
  run: RunView;
}

export function RunDetail({ bridge, path, runs, run }: Props) {
  const previous = previousOf(runs, run);
  const { stages, before, files, error } = useDetail(bridge, path, run, previous);
  const [picked, setPicked] = useState<string | null>(null);
  const lanes = timeline(stages);
  // Sin elegir ninguno, se enseña el que falló
  const shown = stages.find((s) => s.name === picked) ?? lanes.find((l) => l.state === "failed");
  if (error) return <p role="alert" className="px-8 text-bad">{error}</p>;
  return (
    <div className="scroll-thin min-w-0 flex-1 overflow-auto">
      <Head run={run} />
      <Facts run={run} lanes={lanes} middle={median(runs.map((r) => r.seconds))} />
      <Lanes lanes={lanes} onPick={setPicked} />
      <ReachLine key={run.commit} bridge={bridge} path={path} commit={run.commit} />
      {shown && <Output stage={shown} />}
      <div className="grid border-t border-border lg:grid-cols-[1.15fr_1fr]">
        <Comparison changes={compare(stages, before)} previous={previous?.id} />
        <Files files={files} />
      </div>
    </div>
  );
}
