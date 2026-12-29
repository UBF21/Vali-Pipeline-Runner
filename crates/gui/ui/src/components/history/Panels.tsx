import { Clock, FileText, GitCommitHorizontal, type LucideIcon, Rows3, Zap } from "lucide-react";
import { motion } from "motion/react";

import type { FileChange, RunView } from "@/lib/bridge";
import { facts, type Lane } from "@/lib/history";
import { clock } from "@/lib/status";

interface Fact {
  icon: LucideIcon;
  label: string;
  value: string;
  note: string;
  color: string;
}

function factsOf(run: RunView, lanes: Lane[], middle: number): Fact[] {
  const { total, slowest, saved, inRow } = facts(lanes);
  const gap = Math.round(run.seconds - middle);
  return [
    { icon: Clock, label: "Duración", value: clock(run.seconds), note: `${Math.abs(gap)} s ${gap > 0 ? "sobre" : "bajo"} la mediana`, color: "var(--local)" },
    { icon: Zap, label: "Stage más lento", value: slowest?.name ?? "ninguno", note: `${clock(slowest?.seconds ?? 0)} de ${clock(total)}`, color: "var(--busy)" },
    { icon: Rows3, label: "Ahorro en paralelo", value: clock(saved), note: `en fila habría tardado ${clock(inRow)}`, color: "var(--good)" },
    { icon: GitCommitHorizontal, label: "Commit", value: run.commit, note: run.author || "autor desconocido", color: "var(--cloud)" },
  ];
}

export function Facts({ run, lanes, middle }: { run: RunView; lanes: Lane[]; middle: number }) {
  return (
    <div className="grid grid-cols-2 border-b border-border xl:grid-cols-4">
      {factsOf(run, lanes, middle).map(({ icon: Icon, label, value, note, color }, i) => (
        <motion.div key={label} className="flex items-center gap-3 border-r border-border px-6 py-2" initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} transition={{ delay: i * 0.045 }}>
          <span className="flex size-9 shrink-0 items-center justify-center rounded-full" style={{ color, background: `color-mix(in srgb, ${color} 14%, transparent)` }}>
            <Icon size={17} />
          </span>
          <span className="min-w-0">
            <span className="block text-xs text-muted-foreground">{label}</span>
            <span className="block truncate font-display text-lg leading-6 font-extrabold">{value}</span>
            <span className="block truncate text-xs text-muted-foreground">{note}</span>
          </span>
        </motion.div>
      ))}
    </div>
  );
}

export interface Change {
  name: string;
  was: number;
  now: number;
}

function ChangeRow({ change, longest }: { change: Change; longest: number }) {
  const diff = Math.round(change.now - change.was);
  const color = diff > 0 ? "var(--busy)" : "var(--good)";
  const at = (seconds: number) => 4 + (seconds / longest) * 92;
  const sign = diff > 0 ? "+" : diff < 0 ? "−" : "";
  return (
    <div className="grid grid-cols-[120px_minmax(0,1fr)_90px_48px] items-center gap-3 border-t border-border py-1.5 text-xs">
      <span className="truncate">{change.name}</span>
      <span className="relative h-3">
        <motion.span className="absolute top-1 h-1" style={{ background: color }} initial={{ left: `${at(change.was)}%`, width: 0 }} animate={{ left: `${Math.min(at(change.was), at(change.now))}%`, width: `${Math.abs(at(change.now) - at(change.was))}%` }} />
        <span title="antes" className="absolute top-0 -ml-1.5 size-3 rounded-full border-2 border-muted-foreground bg-background" style={{ left: `${at(change.was)}%` }} />
        <span title="esta" className="absolute top-0 -ml-1.5 size-3 rounded-full" style={{ left: `${at(change.now)}%`, background: color }} />
      </span>
      <span className="text-right font-mono text-muted-foreground">{clock(change.was)} → {clock(change.now)}</span>
      <span className="text-right font-mono font-medium" style={{ color }}>{sign}{Math.abs(diff)} s</span>
    </div>
  );
}

export function Comparison({ changes, previous }: { changes: Change[]; previous?: number }) {
  const longest = Math.max(1, ...changes.map((c) => Math.max(c.was, c.now)));
  return (
    <section aria-label="Comparación" className="min-w-0 px-8 py-3">
      <h3 className="m-0 mb-2 text-base font-bold">{previous === undefined ? "Sin corrida anterior" : `Frente a la #${previous}`}</h3>
      {changes.map((change) => <ChangeRow key={change.name} change={change} longest={longest} />)}
    </section>
  );
}

export function Files({ files }: { files: FileChange[] }) {
  const added = files.reduce((sum, f) => sum + f.added, 0);
  const removed = files.reduce((sum, f) => sum + f.removed, 0);
  return (
    <section aria-label="Qué cambió" className="min-w-0 border-l border-border px-6 py-3">
      <h3 className="m-0 mb-2 flex justify-between text-base font-bold">
        Qué cambió
        <span className="font-mono text-xs font-medium"><span className="text-good">+{added}</span> <span className="text-bad">−{removed}</span></span>
      </h3>
      {!files.length && <p className="m-0 text-xs text-muted-foreground">No se pudo leer el commit.</p>}
      {files.slice(0, 8).map((file) => (
        <div key={file.path} className="flex items-center gap-2 border-t border-border py-1 text-xs">
          <FileText size={13} className="shrink-0 text-muted-foreground" />
          <span className="min-w-0 flex-1 truncate font-mono">{file.path}</span>
          <span className="font-mono"><span className="text-good">+{file.added}</span> <span className="text-bad">−{file.removed}</span></span>
        </div>
      ))}
      {files.length > 8 && <p className="m-0 pt-1 text-xs text-muted-foreground">y {files.length - 8} archivos más</p>}
    </section>
  );
}
