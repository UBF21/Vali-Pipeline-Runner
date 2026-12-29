import { motion } from "motion/react";

import type { Lane } from "@/lib/history";
import { clock, LOOK, stageIcon } from "@/lib/status";
import { cn } from "@/lib/utils";

const TICKS = [0, 0.25, 0.5, 0.75, 1];

function color(lane: Lane): string {
  if (lane.state !== "passed") return LOOK[lane.state].color;
  return lane.critical ? "color-mix(in oklab, var(--local) 65%, black)" : "color-mix(in srgb, var(--local) 55%, var(--background))";
}

function Row({ lane, total, index, onPick }: { lane: Lane; total: number; index: number; onPick: (name: string) => void }) {
  const Icon = stageIcon(lane.name);
  const left = `${(lane.start / total) * 100}%`;
  const width = `${(lane.seconds / total) * 100}%`;
  const note = lane.seconds ? `de ${clock(lane.start)} a ${clock(lane.end)}` : LOOK[lane.state].label;
  return (
    <button type="button" onClick={() => onPick(lane.name)} title={`${lane.name}: ${note}. Ver su salida`} className="grid w-full grid-cols-[170px_minmax(0,1fr)_52px] items-center gap-3 rounded-lg px-1 py-1 text-left hover:bg-local/10">
      <span className={cn("flex items-center gap-2 truncate", lane.critical && "font-bold")}>
        <Icon size={15} color={color(lane)} />
        <span className="truncate">{lane.name}</span>
      </span>
      <span className="relative h-3">
        {lane.seconds > 0 ? (
          <motion.span
            className={cn("absolute rounded-full", lane.critical ? "top-0.5 h-2" : "top-1 h-1")}
            style={{ left, background: color(lane) }}
            initial={{ width: 0 }}
            animate={{ width }}
            transition={{ delay: index * 0.04, duration: 0.3 }}
          >
            <span className="absolute top-1/2 -left-1.5 size-3 -translate-y-1/2 rounded-full border-2 bg-background" style={{ borderColor: color(lane) }} />
            <span className="absolute top-1/2 -right-1.5 size-3 -translate-y-1/2 rounded-full" style={{ background: color(lane) }} />
          </motion.span>
        ) : (
          <span className="text-xs text-muted-foreground">{note}</span>
        )}
      </span>
      <span className="text-right font-mono text-xs text-muted-foreground">{lane.seconds ? clock(lane.seconds) : ""}</span>
    </button>
  );
}

export function Lanes({ lanes, onPick }: { lanes: Lane[]; onPick: (name: string) => void }) {
  const total = Math.max(1, ...lanes.map((l) => l.end));
  return (
    <section aria-label="Recorrido" className="px-8 py-3">
      <div className="mb-1 flex items-baseline justify-between">
        <h3 className="m-0 text-base font-bold">Recorrido</h3>
        <span className="flex items-center gap-2 text-xs text-muted-foreground">
          <span className="h-2 w-5 rounded-full" style={{ background: "color-mix(in oklab, var(--local) 65%, black)" }} />
          camino crítico
        </span>
      </div>
      {lanes.map((lane, i) => <Row key={lane.name} lane={lane} total={total} index={i} onPick={onPick} />)}
      <div className="grid grid-cols-[170px_minmax(0,1fr)_52px] gap-3 px-1 font-mono text-xs text-muted-foreground">
        <span />
        <span className="flex justify-between">{TICKS.map((t) => <span key={t}>{clock(total * t)}</span>)}</span>
      </div>
    </section>
  );
}
