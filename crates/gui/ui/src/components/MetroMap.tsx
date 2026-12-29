import { motion } from "motion/react";
import { useEffect, useRef, useState } from "react";

import { type Edge, layout, type MetroLayout, ORIGIN, type Station } from "@/lib/layout";
import type { Stage, StageStatus } from "@/lib/run";
import { clock, LOOK, stageIcon } from "@/lib/status";

import { Burst, LitTrack, Running, veil } from "./StationFx";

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
      <path d={edge.path} stroke="var(--rail)" strokeWidth={6} strokeDasharray={status === "skipped" ? "1 12" : undefined} />
      {lit && <LitTrack path={edge.path} color={LOOK[status].color} running={status === "running"} />}
    </g>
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

/** El disco del centro: pleno si pide atención, en tono suave si ya pasó, vacío si no ha corrido. */
function disc(status: StageStatus, selected: boolean) {
  const { color } = LOOK[status];
  if (status === "waiting") return { background: "transparent", color: "var(--muted-foreground)" };
  if (status === "skipped") return { background: veil(color, 10), color };
  if (status === "passed" && !selected) return { background: veil(color, 14), color };
  return { background: color, color: "#ffffff" };
}

/** El aro de fuera y, alrededor, un velo del mismo color que da la profundidad. */
function frame(status: StageStatus, selected: boolean) {
  const { color } = LOOK[status];
  const halo = status === "waiting" || status === "skipped" ? "transparent" : veil(color, selected ? 20 : 9);
  return {
    border: `2px ${status === "skipped" ? "dashed" : "solid"} ${color}`,
    background: "var(--background)",
    boxShadow: `0 0 0 ${selected ? 9 : 6}px ${halo}`,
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
      className="relative flex size-14 items-center justify-center rounded-full transition-shadow duration-200 focus-visible:outline-2 focus-visible:outline-ring"
      style={frame(stage.status, selected)}
    >
      <motion.span
        key={stage.status}
        className="flex size-10 items-center justify-center rounded-full"
        style={disc(stage.status, selected)}
        initial={{ scale: 0.6, opacity: 0 }}
        animate={{ scale: 1, opacity: 1 }}
        transition={{ type: "spring", duration: 0.45, bounce: 0.3 }}
      >
        <Icon size={20} strokeWidth={2} />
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
      {stage.status === "running" && <Running color={LOOK[stage.status].color} />}
      {stage.status === "passed" && <Burst color={LOOK[stage.status].color} />}
      <StationButton stage={stage} selected={selected} onSelect={onSelect} />
      <span className="pointer-events-none absolute top-[-16px] left-[74px] flex items-baseline gap-2 whitespace-nowrap">
        <span className="font-display text-[18px] font-extrabold">{stage.name}</span>
        <span className="font-mono text-xs text-muted-foreground">{elapsed(stage, now)}</span>
      </span>
    </motion.div>
  );
}

/** La estación de enlace de la que salen todas las vías, cada una por su puerto. */
function Origin({ x, y, span }: MetroLayout["origin"]) {
  const box = { x: x - 11, y: y - span / 2 - 11, width: 22, height: span + 22, rx: 11 };
  return (
    <g>
      <rect {...box} fill="none" stroke="var(--foreground)" strokeOpacity={0.08} strokeWidth={12} />
      <rect {...box} fill="var(--background)" stroke="var(--foreground)" strokeWidth={2} />
      <rect x={x - 4} y={y - span / 2 - 4} width={8} height={span + 8} rx={4} fill="var(--foreground)" />
    </g>
  );
}

/** Primero lo apagado, encima lo que terminó y arriba lo que está en marcha. */
function drawingOrder(status: StageStatus): number {
  if (status === "running") return 2;
  return status === "waiting" || status === "skipped" ? 0 : 1;
}

function Tracks({ map, byName }: { map: MetroLayout; byName: Map<string, Stage> }) {
  return (
    <svg width={map.width} height={map.height} fill="none" strokeLinecap="round" className="absolute top-0 left-0" aria-hidden="true">
      {map.edges
        .map((edge) => ({ edge, status: edgeStatus(edge, byName) }))
        .sort((a, b) => drawingOrder(a.status) - drawingOrder(b.status))
        .map(({ edge, status }) => (
          <Track key={`${edge.from}>${edge.to}`} edge={edge} status={status} />
        ))}
      <Origin {...map.origin} />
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
