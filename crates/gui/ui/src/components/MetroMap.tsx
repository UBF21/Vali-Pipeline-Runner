import { motion } from "motion/react";
import { useEffect, useRef, useState } from "react";

import { type Edge, layout, type MetroLayout, ORIGIN, type Station } from "@/lib/layout";
import type { Stage, StageStatus } from "@/lib/run";
import { clock, LOOK, stageIcon } from "@/lib/status";

interface Props {
  stages: Stage[];
  selected: string | null;
  now: number;
  onSelect: (name: string) => void;
}

function useWidth() {
  const ref = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(1100);
  useEffect(() => {
    const element = ref.current;
    if (!element) return;
    const observer = new ResizeObserver(([entry]) => setWidth(Math.max(720, entry?.contentRect.width ?? 0)));
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  return [ref, width] as const;
}

/** El color de una vía: desde el origen, el del stage al que llega; entre stages, el de su salida. */
function edgeStatus(edge: Edge, byName: Map<string, Stage>): StageStatus {
  const target = byName.get(edge.to)?.status ?? "waiting";
  if (edge.from === ORIGIN) return target;
  const source = byName.get(edge.from)?.status ?? "waiting";
  return source === "passed" || source === "reported" ? source : "waiting";
}

function Track({ edge, status }: { edge: Edge; status: StageStatus }) {
  const lit = status !== "waiting" && status !== "skipped";
  return (
    <g>
      <path d={edge.path} stroke="var(--rail)" strokeWidth={10} strokeDasharray={status === "skipped" ? "1 20" : undefined} />
      {lit && (
        <motion.path
          d={edge.path}
          stroke={LOOK[status].color}
          strokeWidth={10}
          initial={{ pathLength: 0 }}
          animate={{ pathLength: 1 }}
          transition={{ duration: 0.45, ease: [0.23, 1, 0.32, 1] }}
        />
      )}
      {status === "running" && (
        <path d={edge.path} stroke="#ffffff" strokeWidth={3} strokeDasharray="2 16" style={{ animation: "flow .9s linear infinite" }} />
      )}
    </g>
  );
}

function Pulse({ color }: { color: string }) {
  return (
    <motion.span
      className="absolute inset-0 rounded-full"
      style={{ background: color }}
      animate={{ scale: [1, 1.85], opacity: [0.5, 0] }}
      transition={{ duration: 1.6, repeat: Infinity, ease: "easeOut" }}
    />
  );
}

function elapsed(stage: Stage, now: number): string {
  if (stage.status === "running") return clock((now - (stage.startedAt ?? now)) / 1000);
  return stage.seconds === undefined ? LOOK[stage.status].label : clock(stage.seconds);
}

interface StationProps {
  station: Station;
  stage: Stage;
  selected: boolean;
  now: number;
  onSelect: (name: string) => void;
}

/** La estación rellena dice algo: está en marcha, acabó mal o es la elegida. */
function paint(status: StageStatus, selected: boolean) {
  const { color } = LOOK[status];
  const solid = status !== "waiting" && (selected || status !== "passed");
  const quiet = status === "waiting" ? "var(--muted-foreground)" : color;
  return {
    borderColor: color,
    background: solid ? color : "var(--background)",
    color: solid ? "#ffffff" : quiet,
    boxShadow: selected ? `0 0 0 8px color-mix(in srgb, ${color} 22%, transparent)` : "none",
  };
}

function StationButton({ stage, selected, onSelect }: Pick<StationProps, "stage" | "selected" | "onSelect">) {
  const look = LOOK[stage.status];
  const Icon = look.icon ?? stageIcon(stage.name);
  return (
    <button
      type="button"
      onClick={() => onSelect(stage.name)}
      aria-label={`${stage.name}: ${look.label}`}
      aria-pressed={selected}
      className="relative flex size-14 items-center justify-center rounded-full border-[6px] focus-visible:outline-2 focus-visible:outline-ring"
      style={paint(stage.status, selected)}
    >
      <motion.span key={stage.status} initial={{ scale: 0.5 }} animate={{ scale: 1 }} transition={{ type: "spring", duration: 0.4, bounce: 0.35 }}>
        <Icon size={22} strokeWidth={2.4} />
      </motion.span>
    </button>
  );
}

function StationMark({ station, stage, selected, now, onSelect }: StationProps) {
  return (
    <motion.div
      className="absolute"
      style={{ left: station.x - 28, top: station.y - 28, width: 56, height: 56 }}
      initial={{ scale: 0.8, opacity: 0 }}
      animate={{ scale: 1, opacity: 1, x: stage.status === "failed" ? [0, -7, 6, -4, 2, 0] : 0 }}
      transition={{ duration: 0.4, ease: [0.23, 1, 0.32, 1] }}
    >
      {stage.status === "running" && <Pulse color={LOOK[stage.status].color} />}
      <StationButton stage={stage} selected={selected} onSelect={onSelect} />
      <span className="pointer-events-none absolute top-[-14px] left-[62px] flex items-baseline gap-2 whitespace-nowrap">
        <span className="font-display text-[18px] font-extrabold">{stage.name}</span>
        <span className="font-mono text-xs text-muted-foreground">{elapsed(stage, now)}</span>
      </span>
    </motion.div>
  );
}

function Tracks({ map, byName }: { map: MetroLayout; byName: Map<string, Stage> }) {
  return (
    <svg width={map.width} height={map.height} fill="none" strokeLinecap="round" className="absolute top-0 left-0" aria-hidden="true">
      {map.edges.map((edge) => (
        <Track key={`${edge.from}>${edge.to}`} edge={edge} status={edgeStatus(edge, byName)} />
      ))}
      <circle cx={map.origin.x} cy={map.origin.y} r={17} fill="var(--background)" stroke="var(--foreground)" strokeWidth={7} />
    </svg>
  );
}

export function MetroMap({ stages, selected, now, onSelect }: Props) {
  const [ref, width] = useWidth();
  const map = layout(stages, width);
  const byName = new Map(stages.map((s) => [s.name, s]));
  return (
    <div ref={ref} className="w-full">
      <div className="relative" style={{ width: map.width, height: map.height }}>
        <Tracks map={map} byName={byName} />
        {map.stations.map((station) => (
          <StationMark
            key={station.name}
            station={station}
            stage={byName.get(station.name)!}
            selected={selected === station.name}
            now={now}
            onSelect={onSelect}
          />
        ))}
      </div>
    </div>
  );
}
