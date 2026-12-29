import { Cloud, type LucideIcon, Server, ShieldCheck } from "lucide-react";
import { motion } from "motion/react";

import type { EnvironmentView } from "@/lib/bridge";
import { cn } from "@/lib/utils";

const COLORS = ["var(--local)", "var(--busy)", "var(--timeout)", "var(--good)"];
/** Los puntos de commits que caben entre dos estaciones; el resto se cuenta. */
const DOTS = 4;

export const colorOf = (index: number) => COLORS[index % COLORS.length]!;

function iconOf(environment: EnvironmentView): LucideIcon {
  if (environment.protected) return ShieldCheck;
  return environment.kind === "VPS" ? Server : Cloud;
}

function Waiting({ environment, color, joined }: { environment: EnvironmentView; color: string; joined: boolean }) {
  const { pending } = environment;
  return (
    <span className={cn("relative -mr-[60px] flex h-14 min-w-24 flex-1 items-center justify-evenly pr-[60px]", joined && "-ml-[60px] pl-[60px]")}>
      <span className="absolute inset-x-0 h-2" style={{ background: environment.current ? `color-mix(in srgb, ${color} 35%, transparent)` : "var(--rail)" }} />
      {pending.slice(0, DOTS).map((commit, i) => (
        <motion.span key={commit.commit} title={`${commit.commit} ${commit.subject}`} className="relative size-3.5 rounded-full border-[3px] bg-background" style={{ borderColor: color }} initial={{ scale: 0 }} animate={{ scale: 1 }} transition={{ delay: i * 0.08 }} />
      ))}
      {pending.length > DOTS && <span className="relative rounded-full bg-background px-1.5 text-xs font-bold">+{pending.length - DOTS}</span>}
    </span>
  );
}

interface Props {
  environments: EnvironmentView[];
  selected: number;
  onSelect: (index: number) => void;
}

/** Una línea de metro: cada ambiente es una estación y antes de ella esperan sus commits. */
export function Line({ environments, selected, onSelect }: Props) {
  return (
    <div className="scroll-thin flex shrink-0 items-start overflow-x-auto px-12 py-6">
      {environments.map((environment, i) => {
        const Icon = iconOf(environment);
        const color = environment.protected ? "var(--timeout)" : colorOf(i);
        return (
          <div key={environment.name} className="flex flex-1 items-start">
            <Waiting environment={environment} color={color} joined={i > 0} />
            <button type="button" onClick={() => onSelect(i)} aria-pressed={i === selected} className="relative z-10 flex w-44 shrink-0 flex-col items-center gap-1">
              <span className="flex size-14 items-center justify-center rounded-full border-2 bg-background" style={{ borderColor: color, boxShadow: `0 0 0 ${i === selected ? 9 : 5}px color-mix(in srgb, ${color} ${i === selected ? 20 : 9}%, transparent)` }}>
                <span className="flex size-10 items-center justify-center rounded-full" style={{ background: i === selected ? color : `color-mix(in srgb, ${color} 14%, transparent)`, color: i === selected ? "#ffffff" : color }}>
                  <Icon size={20} />
                </span>
              </span>
              <span className="mt-2 font-display text-2xl font-extrabold" style={{ color }}>{environment.name}</span>
              <span className="rounded-full bg-foreground px-3 py-0.5 font-mono text-xs text-background">{environment.current ? `sha-${environment.current.commit}` : "sin desplegar"}</span>
              <span className="text-xs text-muted-foreground">{environment.kind} {environment.place}</span>
            </button>
          </div>
        );
      })}
    </div>
  );
}
