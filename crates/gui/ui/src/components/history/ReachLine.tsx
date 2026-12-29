import { Cloud, GitBranch } from "lucide-react";
import { motion } from "motion/react";
import { useEffect, useState } from "react";

import type { Bridge, Reach } from "@/lib/bridge";

function useReach(bridge: Bridge, path: string, commit: string): Reach[] {
  const [reach, setReach] = useState<Reach[]>([]);
  useEffect(() => {
    // Sin spec o sin git no hay línea que enseñar; el resto del detalle ya avisa de sus fallos
    bridge.runReach(path, commit).then(setReach, () => setReach([]));
  }, [bridge, path, commit]);
  return reach;
}

function Stop({ name, reached, index }: Reach & { index: number }) {
  const color = reached ? "var(--local)" : "var(--rail)";
  const Icon = index === 0 ? GitBranch : Cloud;
  return (
    <div className="flex flex-1 items-start first:flex-none">
      {index > 0 && (
        <span className="mt-[13px] h-1.5 flex-1 overflow-hidden rounded-full bg-rail">
          <motion.span className="block h-full origin-left" style={{ background: color }} initial={{ scaleX: 0 }} animate={{ scaleX: 1 }} transition={{ delay: index * 0.16, duration: 0.28 }} />
        </span>
      )}
      <span className="flex min-w-20 flex-col items-center">
        <span className="flex size-8 items-center justify-center rounded-full border-2" style={{ borderColor: color, background: reached ? color : "var(--background)", color: reached ? "#ffffff" : "var(--muted-foreground)" }}>
          <Icon size={14} />
        </span>
        <span className="text-xs font-semibold">{name}</span>
        <span className="text-[11px] text-muted-foreground">{reached ? "llegó" : "no ha llegado"}</span>
      </span>
    </div>
  );
}

/** Hasta qué ambientes llegó el commit de la corrida. */
export function ReachLine({ bridge, path, commit }: { bridge: Bridge; path: string; commit: string }) {
  const reach = useReach(bridge, path, commit);
  if (!reach.length) return null;
  return (
    <section aria-label="Hasta dónde llegó" className="border-t border-border px-8 py-3">
      <h3 className="m-0 mb-2 text-base font-bold">Hasta dónde llegó</h3>
      <div className="flex items-start">
        {[{ name: "commit", reached: true }, ...reach].map((stop, i) => <Stop key={stop.name} {...stop} index={i} />)}
      </div>
    </section>
  );
}
