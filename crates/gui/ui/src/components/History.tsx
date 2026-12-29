import { Search } from "lucide-react";
import { useState } from "react";

import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import type { Bridge, RunView } from "@/lib/bridge";
import { median } from "@/lib/history";
import { clock } from "@/lib/status";

import { RunChart } from "./history/RunChart";
import { RunDetail } from "./history/RunDetail";
import { RunList } from "./history/RunList";

const FILTERS = { todas: "Todas", correcta: "Correctas", falló: "Fallidas" };

function matches(run: RunView, filter: string, query: string): boolean {
  if (filter !== "todas" && run.result !== filter) return false;
  return `${run.subject} ${run.author} ${run.commit}`.toLowerCase().includes(query.trim().toLowerCase());
}

interface BarProps {
  runs: RunView[];
  filter: string;
  onFilter: (filter: string) => void;
  query: string;
  onQuery: (query: string) => void;
}

function Bar({ runs, filter, onFilter, query, onQuery }: BarProps) {
  const green = runs.filter((r) => r.result === "correcta").length;
  return (
    <div className="flex shrink-0 flex-wrap items-center gap-6 px-12 py-2">
      <h1 className="m-0 font-display text-3xl font-extrabold">Historial</h1>
      <span><strong className="text-lg">{green} de {runs.length}</strong> <span className="text-muted-foreground">en verde</span></span>
      <span><strong className="text-lg">{clock(median(runs.map((r) => r.seconds)))}</strong> <span className="text-muted-foreground">de mediana</span></span>
      <ToggleGroup type="single" variant="outline" size="sm" className="ml-auto" value={filter} onValueChange={(v) => v && onFilter(v)} aria-label="Resultado">
        {Object.entries(FILTERS).map(([id, label]) => <ToggleGroupItem key={id} value={id} className="px-3">{label}</ToggleGroupItem>)}
      </ToggleGroup>
      <label className="flex h-9 items-center gap-2 rounded-full border border-input px-3">
        <Search size={14} className="text-muted-foreground" />
        <input value={query} onChange={(e) => onQuery(e.target.value)} placeholder="Buscar commit o autor" aria-label="Buscar commit o autor" className="w-44 bg-transparent outline-none" />
      </label>
    </div>
  );
}

export function History({ bridge, path, runs }: { bridge: Bridge; path: string; runs: RunView[] }) {
  const [open, setOpen] = useState<number | null>(null);
  const [filter, setFilter] = useState("todas");
  const [query, setQuery] = useState("");
  const shown = runs.filter((run) => matches(run, filter, query));
  const current = shown.find((r) => r.id === open) ?? shown[0];
  if (!runs.length) return <p className="px-12 text-muted-foreground">Este repo todavía no tiene corridas.</p>;
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <Bar runs={runs} filter={filter} onFilter={setFilter} query={query} onQuery={setQuery} />
      <RunChart runs={shown} current={current?.id ?? null} onOpen={setOpen} />
      <div className="flex min-h-0 flex-1">
        <RunList runs={shown} current={current?.id ?? null} onOpen={setOpen} />
        {current ? <RunDetail key={current.id} bridge={bridge} path={path} runs={runs} run={current} /> : <p className="px-8 text-muted-foreground">Ninguna corrida coincide.</p>}
      </div>
    </div>
  );
}
