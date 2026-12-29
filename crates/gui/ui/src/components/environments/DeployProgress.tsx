import { LOOK } from "@/lib/status";
import type { useRun } from "@/lib/useRun";

/** El avance de un despliegue: cada stage con su estado y las últimas líneas que escribió. */
export function DeployProgress({ deploy }: { deploy: ReturnType<typeof useRun> }) {
  const { stages, notices } = deploy.run;
  const active = stages.find((s) => s.status === "running") ?? stages.find((s) => s.status === "failed" || s.status === "timedOut");
  const lines = [...notices, ...(active?.steps.at(-1)?.lines ?? [])].slice(-6);
  return (
    <section aria-label="Despliegue" aria-live="polite" className="shrink-0 border-b border-border px-12 py-3">
      <div className="flex flex-wrap items-center gap-4">
        <strong>{deploy.busy ? "Desplegando" : deploy.status}</strong>
        {stages.map((stage) => (
          <span key={stage.name} className="flex items-center gap-2 text-xs">
            <span className="size-3 rounded-full" style={{ background: LOOK[stage.status].color }} />
            {stage.name} <span className="text-muted-foreground">{LOOK[stage.status].label}</span>
          </span>
        ))}
      </div>
      {lines.length > 0 && <pre className="scroll-thin m-0 mt-2 max-h-32 overflow-auto rounded-lg bg-[#0e0f14] px-3 py-2 font-mono text-xs whitespace-pre-wrap text-[#e8e8ee]">{lines.join("\n")}</pre>}
    </section>
  );
}
