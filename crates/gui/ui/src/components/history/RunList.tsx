import { Ban, Check, type LucideIcon, PanelLeftClose, PanelLeftOpen, X } from "lucide-react";
import { motion } from "motion/react";
import { Fragment, useState } from "react";

import { Button } from "@/components/ui/button";
import type { RunView } from "@/lib/bridge";
import { dayLabel } from "@/lib/history";
import { clock } from "@/lib/status";
import { cn } from "@/lib/utils";

export const RESULT: Record<RunView["result"], { icon: LucideIcon; color: string }> = {
  correcta: { icon: Check, color: "var(--local)" },
  falló: { icon: X, color: "var(--bad)" },
  cancelada: { icon: Ban, color: "var(--cloud)" },
};

export const title = (run: RunView) => run.subject || run.commit;

interface RowProps {
  run: RunView;
  index: number;
  open: boolean;
  onOpen: () => void;
}

function Row({ run, index, open, onOpen }: RowProps) {
  const { icon: Icon, color } = RESULT[run.result];
  return (
    <motion.li className="relative" initial={{ opacity: 0, x: -14 }} animate={{ opacity: 1, x: 0 }} transition={{ delay: Math.min(index, 9) * 0.035, duration: 0.26 }}>
      <span className="absolute top-0 bottom-0 left-[24px] w-1 bg-rail/60" aria-hidden="true" />
      <button type="button" onClick={onOpen} aria-pressed={open} className={cn("group relative flex w-full items-center gap-3 rounded-xl px-3 py-2 text-left", open && "bg-local/10")}>
        <span className="flex size-7 shrink-0 items-center justify-center rounded-full text-white ring-4 ring-background transition-transform group-hover:scale-110" style={{ background: color }}>
          <Icon size={15} strokeWidth={3} />
        </span>
        <span className="min-w-0 flex-1">
          <span className="block truncate font-semibold">{title(run)}</span>
          <span className="block truncate text-xs text-muted-foreground">#{run.id} {run.author || run.commit}, {run.event}</span>
        </span>
        <span className="text-right">
          <span className="block font-mono text-xs">{clock(run.seconds)}</span>
          <span className="block text-xs font-bold" style={{ color }}>{run.result}</span>
        </span>
      </button>
    </motion.li>
  );
}

interface Props {
  runs: RunView[];
  current: number | null;
  onOpen: (run: number) => void;
}

function Rows({ runs, current, onOpen }: Props) {
  const now = new Date();
  return (
    <ul className="m-0 list-none px-2 pb-4">
      {runs.map((run, i) => {
        const day = dayLabel(run.started_at, now);
        const first = i === 0 || dayLabel(runs[i - 1]!.started_at, now) !== day;
        return (
          <Fragment key={run.id}>
            {first && <li className="px-3 pt-3 pb-1 font-bold text-muted-foreground">{day}</li>}
            <Row run={run} index={i} open={run.id === current} onOpen={() => onOpen(run.id)} />
          </Fragment>
        );
      })}
    </ul>
  );
}

/** Colapsada no deja elementos: solo el botón para abrirla. */
export function RunList(props: Props) {
  const [wide, setWide] = useState(true);
  return (
    <motion.aside className="scroll-thin shrink-0 overflow-x-hidden overflow-y-auto border-r border-border" initial={false} animate={{ width: wide ? 360 : 64 }} transition={{ duration: 0.25 }}>
      <div className="flex items-center justify-between p-3">
        {wide && <strong>{props.runs.length} corridas</strong>}
        <Button variant="ghost" size="icon" onClick={() => setWide(!wide)} aria-label={wide ? "Colapsar la lista" : "Abrir la lista"}>
          {wide ? <PanelLeftClose /> : <PanelLeftOpen />}
        </Button>
      </div>
      {wide && <Rows {...props} />}
    </motion.aside>
  );
}
