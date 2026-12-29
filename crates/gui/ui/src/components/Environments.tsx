import { Check, Copy, Square, Undo2 } from "lucide-react";
import { useEffect, useState } from "react";

import { Button } from "@/components/ui/button";
import type { Bridge, DeployRequest, EnvironmentView } from "@/lib/bridge";
import { command } from "@/lib/command";
import { useRun } from "@/lib/useRun";

import { Confirm } from "./environments/Confirm";
import { DeployProgress } from "./environments/DeployProgress";
import { Line } from "./environments/Line";
import { Trip } from "./environments/Trip";

function CopyCommand({ text }: { text: string | null }) {
  const [copied, setCopied] = useState(false);
  if (text === null) return <p className="m-0 mt-2 text-xs text-muted-foreground">La ruta o el nombre del ambiente tienen caracteres que la terminal interpretaría: no se ofrece el comando.</p>;
  const copy = () => void navigator.clipboard.writeText(text).then(() => setCopied(true));
  return (
    <div className="mt-2 flex items-center gap-2 rounded-lg bg-[#0e0f14] py-1 pr-1 pl-3 text-[#e8e8ee]">
      <code className="min-w-0 flex-1 truncate font-mono text-xs" title={text}>{text}</code>
      <Button variant="ghost" size="icon" className="text-[#e8e8ee] hover:bg-[#262833] hover:text-white" onClick={copy} aria-label="Copiar el comando">
        {copied ? <Check /> : <Copy />}
      </Button>
    </div>
  );
}

function Pending({ environment }: { environment: EnvironmentView }) {
  const { pending, current } = environment;
  return (
    <section aria-label="Por llegar" className="scroll-thin min-w-0 overflow-auto px-12 py-4">
      <h3 className="m-0 mb-2 text-base font-bold">Viajan a {environment.name} <span className="text-xs font-normal text-muted-foreground">{pending.length} commits</span></h3>
      {!environment.compared && <p className="m-0 text-bad">No se pudo comparar con la rama {environment.branch}: tráela con git y vuelve a mirar.</p>}
      {environment.compared && !pending.length && <p className="m-0 text-muted-foreground">{current ? "Está al día con la rama." : "Nunca se ha desplegado desde este equipo."}</p>}
      {pending.map((commit) => (
        <div key={commit.commit} className="flex items-center gap-3 border-t border-border py-2">
          <span className="flex size-8 shrink-0 items-center justify-center rounded-full bg-muted text-xs font-bold">{commit.author.split(" ").map((p) => p[0]).join("").slice(0, 2)}</span>
          <span className="min-w-0 flex-1">
            <span className="block truncate font-semibold">{commit.subject}</span>
            <span className="block text-xs text-muted-foreground">{commit.author}, {new Date(commit.at * 1000).toLocaleString()}</span>
          </span>
          <span className="rounded-md border border-border px-2 font-mono text-xs">{commit.commit}</span>
        </div>
      ))}
    </section>
  );
}

interface ActionsProps {
  path: string;
  environment: EnvironmentView;
  busy: boolean;
  onStart: (request: DeployRequest) => void;
}

function Actions({ path, environment, busy, onStart }: ActionsProps) {
  const { previous, current, name } = environment;
  const start = (action: DeployRequest["action"]) => (confirm: string | null) => onStart({ action, environment: name, confirm });
  return (
    <section aria-label="Desplegar y volver atrás" className="scroll-thin overflow-auto border-l border-border px-8 py-4">
      <h3 className="m-0 text-base font-bold">Llevar a {environment.name}</h3>
      <p className="m-0 text-xs text-muted-foreground">Despliega la rama {environment.branch}, que debe estar al día con el remoto.</p>
      <Confirm key={`go-${name}`} label={`Llevar a ${name}`} environment={environment} busy={busy} onConfirm={start("deploy")} />
      <CopyCommand key={`deploy-${environment.name}`} text={command("deploy", path, environment)} />
      <h3 className="m-0 mt-6 flex items-center gap-2 text-base font-bold"><Undo2 size={16} /> Marcha atrás</h3>
      {previous && current ? (
        <>
          <p className="m-0 text-xs text-muted-foreground">De sha-{current.commit} a <span className="font-mono text-bad">sha-{previous.commit}</span>, sin reconstruir. Las migraciones no se deshacen.</p>
          <Confirm key={`back-${name}`} label="Volver a la anterior" environment={environment} busy={busy} onConfirm={start("rollback")} danger />
          <CopyCommand key={`rollback-${environment.name}`} text={command("rollback", path, environment)} />
        </>
      ) : (
        <p className="m-0 text-xs text-muted-foreground">No hay una versión anterior registrada.</p>
      )}
    </section>
  );
}

/** `changed` vuelve a leerlos: al terminar un despliegue cambia lo que hay puesto. */
function useEnvironments(bridge: Bridge, path: string, changed: string) {
  const [environments, setEnvironments] = useState<EnvironmentView[] | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    let stale = false;
    bridge.listEnvironments(path).then(
      (read) => {
        if (stale) return;
        setEnvironments(read);
        setError("");
      },
      (e) => !stale && setError(String(e)),
    );
    return () => void (stale = true);
  }, [bridge, path, changed]);
  return { environments, error };
}

interface Props {
  bridge: Bridge;
  path: string;
  onBusy: (busy: boolean) => void;
  /** Hay una corrida en marcha: no se despliega a la vez. */
  locked?: boolean;
  onDeployed?: () => void;
  /** Al volver a la pestaña se relee: pudo haber despliegues desde la terminal. */
  visible?: boolean;
}

export function Environments({ bridge, path, onBusy, visible = true, locked = false, onDeployed }: Props) {
  const deploy = useRun(bridge);
  const { environments, error } = useEnvironments(bridge, path, `${deploy.state}-${visible}`);
  useEffect(() => onBusy(deploy.busy), [deploy.busy, onBusy]);
  useEffect(() => {
    if (deploy.state === "done") onDeployed?.();
  }, [deploy.state]);
  const [selected, setSelected] = useState(0);
  if (!environments) return error ? <p role="alert" className="px-12 text-bad">{error}</p> : null;
  const environment = environments[selected];
  if (!environment) return <div className="px-12 text-muted-foreground"><p>El spec no declara ambientes.</p><p>Agrega <code className="font-mono">environments</code> a <code className="font-mono">.vali-pipeline/spec.json</code> para ver qué hay desplegado en cada uno.</p></div>;
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <h1 className="m-0 px-12 pt-2 font-display text-3xl font-extrabold">Dónde está cada cambio</h1>
      {error && <p role="alert" className="m-0 px-12 text-bad">{error}</p>}
      <Line environments={environments} selected={selected} onSelect={setSelected} />
      {environment.problem && <p className="m-0 px-12 py-2 text-busy">{environment.problem}</p>}
      <Trip steps={environment.steps} />
      {deploy.state !== "idle" && <DeployProgress deploy={deploy} />}
      {deploy.status && deploy.state === "idle" && <p role="alert" className="px-12 py-2 text-bad">{deploy.status}</p>}
      {deploy.busy && (
        <Button variant="outline" size="sm" className="mx-12 mt-2 w-fit border-bad text-bad" onClick={deploy.cancel}>
          <Square /> Cancelar
        </Button>
      )}
      <div className="grid min-h-0 flex-1 grid-cols-[minmax(0,1fr)_minmax(320px,420px)]">
        <Pending environment={environment} />
        <Actions path={path} environment={environment} busy={deploy.busy || locked} onStart={(request) => void deploy.launch((onMessage) => bridge.startDeploy(path, request, onMessage))} />
      </div>
    </div>
  );
}
