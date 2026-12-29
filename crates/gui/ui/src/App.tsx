import { FolderOpen, Play, Square } from "lucide-react";
import { MotionConfig } from "motion/react";
import { useEffect, useState } from "react";

import { Console } from "@/components/Console";
import { Environments } from "@/components/Environments";
import { History } from "@/components/History";
import { FoldedMap } from "@/components/FoldedMap";
import { RightNow } from "@/components/RightNow";
import { Button } from "@/components/ui/button";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import type { Bridge, Overview } from "@/lib/bridge";
import type { Stage } from "@/lib/run";
import { clock } from "@/lib/status";
import { useRepo } from "@/lib/useRepo";
import { useRun } from "@/lib/useRun";
import { cn } from "@/lib/utils";

type View = "pipeline" | "history" | "environments";
const EVENTS = { pullRequest: "Pull request", push: "Push", manual: "Manual" };

/** Antes de correr, el mapa enseña lo que correría con ese evento. */
function preview(overview: Overview, event: string): Stage[] {
  const stages = overview.stages.filter((s) => s.events.includes(event));
  return stages.map((s) => ({ name: s.name, dependsOn: s.dependsOn, status: "waiting", steps: [] }));
}

function Header({ name, view, onView, onPick, busy }: { name?: string; view: View; onView: (v: View) => void; onPick: () => void; busy: boolean }) {
  const tab = (id: View, label: string) => (
    <button type="button" onClick={() => onView(id)} className={cn("border-b-[3px] py-2", view === id ? "border-foreground" : "border-transparent text-muted-foreground")}>
      {label}
    </button>
  );
  return (
    <header className="flex h-15 shrink-0 items-center gap-3 px-12">
      <svg width="28" height="28" viewBox="0 0 32 32" fill="none" strokeWidth="4" strokeLinecap="round" aria-hidden="true">
        <path d="M5 7 L16 25" stroke="var(--local)" />
        <path d="M27 7 L16 25" stroke="var(--cloud)" />
        <circle cx="16" cy="25" r="4" fill="var(--foreground)" />
      </svg>
      <span className="font-display text-lg font-extrabold">vali</span>
      {name && <span className="font-semibold">/ {name}</span>}
      <Button variant="ghost" size="sm" onClick={onPick} disabled={busy}><FolderOpen /> {name ? "Cambiar" : "Abrir un repo"}</Button>
      <nav className="ml-auto flex gap-7 font-medium">{tab("pipeline", "Pipeline")}{tab("history", "Historial")}{tab("environments", "Ambientes")}</nav>
    </header>
  );
}

function Findings({ overview }: { overview: Overview }) {
  if (!overview.findings.length) return null;
  return (
    <ul className="m-0 list-none px-12 py-1 text-sm">
      {overview.findings.map((f) => <li key={f.text} className={f.level === "error" ? "text-bad" : "text-busy"}>{f.text}</li>)}
    </ul>
  );
}

interface TitleProps {
  run: ReturnType<typeof useRun>;
  valid: boolean;
  event: string;
  onEvent: (event: string) => void;
  onRun: () => void;
  locked: boolean;
}

function Title({ run, valid, event, onEvent, onRun, locked }: TitleProps) {
  const done = run.run.stages.filter((s) => s.status === "passed" || s.status === "reported").length;
  return (
    <div className="flex flex-wrap items-center gap-8 px-12 pt-2">
      <div>
        <h1 className="m-0 font-display text-4xl font-extrabold tracking-tight">{run.busy ? "Corriendo" : run.status || "Lista para correr"}</h1>
        <ToggleGroup type="single" variant="outline" size="sm" value={event} onValueChange={(v) => v && onEvent(v)} disabled={run.busy} className="mt-2" aria-label="Evento">
          {Object.entries(EVENTS).map(([id, label]) => <ToggleGroupItem key={id} value={id} className="px-3">{label}</ToggleGroupItem>)}
        </ToggleGroup>
      </div>
      <div className="ml-auto flex items-baseline gap-8">
        {run.state !== "idle" && (
          <>
            <span><strong className="font-display text-4xl">{clock(run.elapsed)}</strong> <span className="text-muted-foreground">transcurridos</span></span>
            <span><strong className="font-display text-4xl">{done}/{run.run.stages.length}</strong> <span className="text-muted-foreground">stages</span></span>
          </>
        )}
        {run.busy ? (
          <Button variant="outline" className="self-center rounded-full border-2 border-bad font-bold text-bad" onClick={run.cancel} disabled={run.state === "cancelling"}>
            <Square /> {run.state === "cancelling" ? "Cancelando…" : "Cancelar corrida"}
          </Button>
        ) : (
          <Button className="self-center rounded-full font-bold" onClick={onRun} disabled={!valid || locked}><Play /> Correr</Button>
        )}
      </div>
    </div>
  );
}

interface PipelineProps {
  bridge: Bridge;
  repo: ReturnType<typeof useRepo>;
  onBusy: (busy: boolean) => void;
  /** Hay algo corriendo en la otra pestaña: solo una cosa a la vez. */
  locked: boolean;
}

function Pipeline({ bridge, repo, onBusy, locked }: PipelineProps) {
  const run = useRun(bridge);
  useEffect(() => onBusy(run.busy), [run.busy, onBusy]);
  const [event, setEvent] = useState("pullRequest");
  const [selected, setSelected] = useState<string | null>(null);
  const [console_, setConsole] = useState(false);
  const overview = repo.overview!;
  const stages = run.run.stages.length ? run.run.stages : preview(overview, event);
  const select = (name: string) => {
    setSelected(name);
    setConsole(true);
  };

  useEffect(() => {
    if (run.state === "done") void repo.refresh(repo.path);
  }, [run.state]);

  return (
    <main className="relative flex min-h-0 flex-1 flex-col">
      <Title locked={locked} run={run} valid={overview.valid} event={event} onEvent={(e) => { setEvent(e); run.reset(); }} onRun={() => void run.start(repo.path, event)} />
      <Findings overview={overview} />
      <div className="scroll-thin min-h-0 flex-1 overflow-auto pb-24">
        {!stages.length && <p className="px-12 text-muted-foreground">Ningún stage corre con este evento.</p>}
        <FoldedMap stages={stages} selected={selected} now={run.now} onSelect={select} />
        <RightNow stages={stages} usual={repo.usual} now={run.now} onSelect={select} />
      </div>
      <Console open={console_} stages={stages} selected={selected} notices={run.run.notices} onSelect={setSelected} onToggle={() => setConsole(!console_)} />
    </main>
  );
}

interface BodyProps {
  bridge: Bridge;
  repo: ReturnType<typeof useRepo>;
  view: View;
  running: boolean;
  deploying: boolean;
  onRunning: (busy: boolean) => void;
  onDeploying: (busy: boolean) => void;
}

function Body({ bridge, repo, view, running, deploying, onRunning, onDeploying }: BodyProps) {
  if (!repo.overview) return <p className="px-12 text-muted-foreground">Abre la carpeta de un repo que tenga `.vali-pipeline/spec.json`.</p>;
  return (
    <>
      {/* Oculta en lugar de desmontada: una corrida en marcha no se pierde al mirar el historial */}
      <div className={cn("flex min-h-0 flex-1 flex-col", view !== "pipeline" && "hidden")}><Pipeline key={repo.path} bridge={bridge} repo={repo} onBusy={onRunning} locked={deploying} /></div>
      {view === "history" && <History bridge={bridge} path={repo.path} runs={repo.runs} />}
      {/* También oculta en lugar de desmontada: un despliegue en marcha no se pierde al cambiar de pestaña */}
      <div className={cn("flex min-h-0 flex-1 flex-col", view !== "environments" && "hidden")}>
        <Environments
          key={repo.path}
          bridge={bridge}
          path={repo.path}
          onBusy={onDeploying}
          locked={running}
          onDeployed={() => void repo.refresh(repo.path)}
          visible={view === "environments"}
        />
      </div>
    </>
  );
}

export function App({ bridge }: { bridge: Bridge }) {
  const repo = useRepo(bridge);
  const [view, setView] = useState<View>("pipeline");
  const [running, setRunning] = useState(false);
  const [deploying, setDeploying] = useState(false);

  return (
    <MotionConfig reducedMotion="user">
      <div className="flex h-screen flex-col">
        <Header name={repo.overview?.name} view={view} onView={setView} onPick={() => void repo.pick()} busy={running || deploying} />
        {repo.error && <p role="alert" className="px-12 text-bad">{repo.error}</p>}
        <Body bridge={bridge} repo={repo} view={view} running={running} deploying={deploying} onRunning={setRunning} onDeploying={setDeploying} />
      </div>
    </MotionConfig>
  );
}
