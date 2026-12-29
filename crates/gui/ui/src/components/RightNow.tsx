import { motion } from "motion/react";

import type { Stage } from "@/lib/run";
import { clock } from "@/lib/status";

/** Segundos que tardó cada stage en la última corrida correcta. */
export type Usual = Record<string, number>;

interface Props {
  stages: Stage[];
  usual: Usual;
  now: number;
  onSelect: (name: string) => void;
}

function Working({ stage, usual, now, onSelect }: { stage: Stage; usual?: number; now: number; onSelect: Props["onSelect"] }) {
  const run = (now - (stage.startedAt ?? now)) / 1000;
  const line = stage.steps.at(-1)?.lines.at(-1);
  const note = usual === undefined ? "sin corridas anteriores" : `${run < usual ? "suele tardar" : "ya pasó su tiempo habitual,"} ${clock(usual)}`;
  return (
    <button type="button" onClick={() => onSelect(stage.name)} className="flex min-w-64 flex-1 flex-col gap-2 border-r border-border py-3 pr-6 text-left">
      <span className="flex items-center gap-2">
        <motion.span className="size-2.5 rounded-full bg-busy" animate={{ opacity: [1, 0.35, 1] }} transition={{ duration: 1.4, repeat: Infinity }} />
        <span className="font-bold">{stage.name}</span>
        <span className="truncate text-muted-foreground">{stage.steps.at(-1)?.name}</span>
        <span className="ml-auto font-mono text-xs text-muted-foreground">{clock(run)}</span>
      </span>
      <span className="truncate rounded-lg bg-[#0e0f14] px-3 py-2 font-mono text-xs text-[#e8e8ee]">{line ?? "…"}</span>
      {usual !== undefined && (
        <span className="h-1 overflow-hidden rounded-full bg-rail">
          <span className="block h-1 bg-busy transition-[width] duration-1000 ease-linear" style={{ width: `${Math.min(96, (run / usual) * 100)}%` }} />
        </span>
      )}
      <span className="text-xs text-muted-foreground">{note}</span>
    </button>
  );
}

export function RightNow({ stages, usual, now, onSelect }: Props) {
  const working = stages.filter((s) => s.status === "running");
  if (!working.length) return null;
  const waiting = stages.filter((s) => s.status === "waiting");
  return (
    <section aria-label="Ahora mismo" className="px-12">
      <h2 className="m-0 font-display text-[19px] font-extrabold">Ahora mismo</h2>
      <div className="mt-3 flex gap-6 overflow-x-auto border-t border-rail">
        {working.map((stage) => <Working key={stage.name} stage={stage} usual={usual[stage.name]} now={now} onSelect={onSelect} />)}
        {waiting.length > 0 && (
          <div className="w-64 shrink-0 py-3">
            <span className="font-bold">Después</span>
            <ul className="m-0 mt-2 list-none p-0">
              {waiting.slice(0, 4).map((s) => <li key={s.name} className="py-1 font-semibold">{s.name}</li>)}
              {waiting.length > 4 && <li className="text-muted-foreground">y {waiting.length - 4} más</li>}
            </ul>
          </div>
        )}
      </div>
    </section>
  );
}
