import { motion } from "motion/react";

import type { RunView } from "@/lib/bridge";
import { clock } from "@/lib/status";
import { cn } from "@/lib/utils";

import { RESULT } from "./RunList";

/** Las últimas que caben; la lista tiene todas. */
const SHOWN = 30;

interface Props {
  runs: RunView[];
  current: number | null;
  onOpen: (run: number) => void;
}

/** Una barra por corrida, de la más antigua a la más reciente, alta según lo que tardó. */
export function RunChart({ runs, current, onOpen }: Props) {
  const shown = runs.slice(0, SHOWN).reverse();
  const longest = Math.max(1, ...shown.map((r) => r.seconds));
  return (
    <div className="flex h-24 shrink-0 items-end gap-1 border-b border-border px-12 pb-1">
      {shown.map((run, i) => (
        <button
          key={run.id}
          type="button"
          onClick={() => onOpen(run.id)}
          aria-label={`Corrida ${run.id}: ${run.result}, ${clock(run.seconds)}`}
          title={`#${run.id} ${run.result}, ${clock(run.seconds)}`}
          aria-pressed={run.id === current}
          className={cn("flex h-full max-w-16 min-w-2 flex-1 flex-col items-center justify-end gap-1 rounded-md", run.id === current && "bg-local/10")}
        >
          <motion.span
            className="w-3 rounded-t-sm"
            style={{ background: RESULT[run.result].color, opacity: run.id === current ? 1 : 0.5 }}
            initial={{ height: 0 }}
            animate={{ height: Math.max(3, (run.seconds / longest) * 62) }}
            transition={{ delay: i * 0.015, duration: 0.35 }}
          />
          <span className="text-[10px] text-muted-foreground">#{run.id}</span>
        </button>
      ))}
    </div>
  );
}
