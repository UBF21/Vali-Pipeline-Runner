import { ChevronRight, Maximize2, Minimize2, SquareTerminal } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useState } from "react";

import { Button } from "@/components/ui/button";
import type { Stage, Step } from "@/lib/run";
import { LOOK } from "@/lib/status";
import { cn } from "@/lib/utils";

interface Props {
  open: boolean;
  stages: Stage[];
  selected: string | null;
  notices: string[];
  onSelect: (name: string) => void;
  onToggle: () => void;
}

const GHOST = "text-[#e8e8ee] hover:bg-[#262833] hover:text-white";

function StepBlock({ step, query }: { step: Step; query: string }) {
  const [folded, setFolded] = useState(false);
  const lines = query ? step.lines.filter((line) => line.toLowerCase().includes(query)) : step.lines;
  if (query && !lines.length) return null;
  const open = query !== "" || !folded;
  return (
    <div>
      <button type="button" onClick={() => setFolded(!folded)} aria-expanded={open} className="flex min-h-8 w-full items-center gap-3 px-10 text-left text-[#a9bfd4]">
        <ChevronRight size={14} className={cn("transition-transform", open && "rotate-90")} />
        <span className="flex-1 font-medium">{step.name || "Salida"}</span>
        <span className="text-[#9a9ba6]">{step.seconds === undefined ? "en curso" : `${step.seconds.toFixed(1)} s`}</span>
      </button>
      {open && <pre className="m-0 px-16 whitespace-pre-wrap break-all">{lines.join("\n")}</pre>}
    </div>
  );
}

function Output({ stage, notices, query }: { stage?: Stage; notices: string[]; query: string }) {
  return (
    <div className="scroll-thin min-h-0 flex-1 overflow-auto pb-4 font-mono text-[13px] leading-6">
      {notices.length > 0 && <pre className="m-0 px-10 whitespace-pre-wrap text-[#cfa66a]">{notices.join("\n")}</pre>}
      {stage?.steps.map((step, i) => <StepBlock key={`${stage.name}/${i}`} step={step} query={query} />)}
      {!stage?.steps.length && <p className="px-10 text-[#9a9ba6]">{stage ? "Todavía no empezó." : "Elige una estación para ver su salida."}</p>}
    </div>
  );
}

function Tabs({ stages, selected, onSelect }: Pick<Props, "stages" | "selected" | "onSelect">) {
  return (
    <div className="scroll-thin flex min-w-0 flex-1 gap-1 overflow-x-auto">
      {stages.map((stage) => (
        <Button key={stage.name} variant="ghost" onClick={() => onSelect(stage.name)} className={cn(GHOST, "shrink-0", selected === stage.name && "bg-[#262833]")}>
          <span className="size-2 rounded-full" style={{ background: LOOK[stage.status].color }} />
          {stage.name}
        </Button>
      ))}
    </div>
  );
}

function Panel({ stages, selected, notices, onSelect, onToggle }: Omit<Props, "open">) {
  const [query, setQuery] = useState("");
  const [large, setLarge] = useState(false);
  const stage = stages.find((s) => s.name === selected);
  return (
    <motion.section
      aria-label="Consola"
      className="absolute inset-x-0 bottom-0 z-20 flex flex-col bg-[#0e0f14] text-[#e8e8ee] shadow-[0_-12px_32px_rgba(14,15,20,.18)]"
      style={{ borderTop: `4px solid ${stage ? LOOK[stage.status].color : "#3a3c49"}` }}
      initial={{ y: "100%" }}
      animate={{ y: 0, height: large ? "100%" : "46%" }}
      exit={{ y: "100%" }}
      transition={{ duration: 0.28, ease: [0.23, 1, 0.32, 1] }}
    >
      <div className="flex items-center gap-2 px-8 py-2">
        <Tabs stages={stages} selected={selected} onSelect={onSelect} />
        <input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Buscar en la salida" aria-label="Buscar en la salida" className="h-9 w-52 rounded-lg border border-[#2b2d38] bg-[#16171f] px-3" />
        <Button variant="ghost" size="icon" className={GHOST} onClick={() => setLarge(!large)} aria-label={large ? "Restaurar tamaño" : "Ampliar consola"}>
          {large ? <Minimize2 /> : <Maximize2 />}
        </Button>
        <Button variant="ghost" size="icon" className={cn(GHOST, "bg-[#262833]")} onClick={onToggle} aria-label="Cerrar consola" aria-pressed="true">
          <SquareTerminal />
        </Button>
      </div>
      <Output stage={stage} notices={notices} query={query.trim().toLowerCase()} />
    </motion.section>
  );
}

/** Se superpone sin mover el mapa; cerrada solo queda su botón. */
export function Console({ open, ...props }: Props) {
  return (
    <>
      {!open && (
        <motion.button
          type="button"
          onClick={props.onToggle}
          aria-label="Abrir consola"
          title="Abrir consola"
          className="absolute right-8 bottom-6 z-20 flex size-12 items-center justify-center rounded-xl bg-[#0e0f14] text-[#e8e8ee] shadow-lg"
          initial={{ scale: 0.8, opacity: 0 }}
          animate={{ scale: 1, opacity: 1 }}
          whileTap={{ scale: 0.95 }}
        >
          <SquareTerminal size={22} />
        </motion.button>
      )}
      <AnimatePresence>{open && <Panel {...props} />}</AnimatePresence>
    </>
  );
}
