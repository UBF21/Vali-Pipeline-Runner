import { Ban, Check, PanelLeftClose, PanelLeftOpen, X } from "lucide-react";
import { motion } from "motion/react";
import { useEffect, useState } from "react";

import { Button } from "@/components/ui/button";
import type { Bridge, RunView, StageLog } from "@/lib/bridge";
import { clock } from "@/lib/status";
import { cn } from "@/lib/utils";

const RESULT = {
  correcta: { icon: Check, color: "var(--local)" },
  falló: { icon: X, color: "var(--bad)" },
  cancelada: { icon: Ban, color: "var(--cloud)" },
};

function Row({ run, index, open, onOpen }: { run: RunView; index: number; open: boolean; onOpen: () => void }) {
  const { icon: Icon, color } = RESULT[run.result];
  return (
    <motion.li initial={{ opacity: 0, x: -14 }} animate={{ opacity: 1, x: 0 }} transition={{ delay: Math.min(index, 9) * 0.035, duration: 0.26 }}>
      <button type="button" onClick={onOpen} aria-pressed={open} className={cn("flex w-full items-center gap-3 rounded-xl px-3 py-2 text-left", open && "bg-muted")}>
        <span className="flex size-7 shrink-0 items-center justify-center rounded-full text-white" style={{ background: color }}>
          <Icon size={15} strokeWidth={3} />
        </span>
        <span className="min-w-0 flex-1">
          <span className="block font-mono font-semibold">{run.commit}</span>
          <span className="block truncate text-xs text-muted-foreground">#{run.id} {run.event}, {new Date(run.started_at * 1000).toLocaleString()}</span>
        </span>
        <span className="text-xs font-bold" style={{ color }}>{run.result}</span>
      </button>
    </motion.li>
  );
}

function Detail({ stages }: { stages: StageLog[] }) {
  const longest = Math.max(1, ...stages.map((s) => s.seconds));
  return (
    <div className="scroll-thin min-w-0 flex-1 overflow-auto px-8 py-4">
      {stages.map((s) => (
        <details key={s.name} className="border-b border-border py-2">
          <summary className="grid cursor-pointer grid-cols-[180px_minmax(0,1fr)_60px_120px] items-center gap-4">
            <span className="truncate font-semibold">{s.name}</span>
            <span className="h-2 rounded-full bg-rail">
              <motion.span className="block h-2 rounded-full bg-local" initial={{ width: 0 }} animate={{ width: `${(s.seconds / longest) * 100}%` }} />
            </span>
            <span className="font-mono text-xs">{clock(s.seconds)}</span>
            <span className="text-xs text-muted-foreground">{s.status}</span>
          </summary>
          <pre className="mt-2 rounded-lg bg-[#0e0f14] p-4 font-mono text-xs whitespace-pre-wrap text-[#e8e8ee]">{s.log}</pre>
        </details>
      ))}
    </div>
  );
}

function useLog(bridge: Bridge, path: string, run: number | null) {
  const [stages, setStages] = useState<StageLog[]>([]);
  const [error, setError] = useState("");
  useEffect(() => {
    if (run === null) return;
    bridge.runLog(path, run).then(setStages, (e) => setError(String(e)));
  }, [bridge, path, run]);
  return { stages, error };
}

interface SidebarProps {
  runs: RunView[];
  current: number | null;
  onOpen: (run: number) => void;
}

function Sidebar({ runs, current, onOpen }: SidebarProps) {
  const [wide, setWide] = useState(true);
  return (
      <motion.aside className="scroll-thin shrink-0 overflow-auto border-r border-border" animate={{ width: wide ? 380 : 64 }} transition={{ duration: 0.25 }}>
        <div className="flex items-center justify-between p-3">
          {wide && <strong>{runs.length} corridas</strong>}
          <Button variant="ghost" size="icon" onClick={() => setWide(!wide)} aria-label={wide ? "Colapsar la lista" : "Abrir la lista"}>
            {wide ? <PanelLeftClose /> : <PanelLeftOpen />}
          </Button>
        </div>
        {wide && <ul className="m-0 list-none px-2 pb-4">{runs.map((run, i) => <Row key={run.id} run={run} index={i} open={run.id === current} onOpen={() => onOpen(run.id)} />)}</ul>}
      </motion.aside>
  );
}

export function History({ bridge, path, runs }: { bridge: Bridge; path: string; runs: RunView[] }) {
  const [open, setOpen] = useState<number | null>(null);
  const current = open ?? runs[0]?.id ?? null;
  const { stages, error } = useLog(bridge, path, current);
  return (
    <div className="flex min-h-0 flex-1 border-t border-border">
      <Sidebar runs={runs} current={current} onOpen={setOpen} />
      {error ? <p role="alert" className="px-8 text-bad">{error}</p> : <Detail stages={stages} />}
      {!runs.length && <p className="px-8 text-muted-foreground">Este repo todavía no tiene corridas.</p>}
    </div>
  );
}
