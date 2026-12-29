import { useState } from "react";

import { Button } from "@/components/ui/button";
import type { EnvironmentView } from "@/lib/bridge";
import { cn } from "@/lib/utils";

interface Props {
  label: string;
  environment: EnvironmentView;
  busy: boolean;
  /** Recibe el nombre escrito en los ambientes protegidos; `null` en los demás. */
  onConfirm: (confirm: string | null) => void;
  danger?: boolean;
}

function Question({ label, environment, busy, onConfirm, danger, onClose }: Props & { onClose: () => void }) {
  const [typed, setTyped] = useState("");
  const { name } = environment;
  const locked = environment.protected && typed !== name;
  const accept = () => {
    onConfirm(environment.protected ? typed : null);
    onClose();
  };
  return (
    <div className="mt-2 flex flex-wrap items-center gap-2 rounded-xl border border-border p-2">
      {environment.protected && (
        <input value={typed} onChange={(e) => setTyped(e.target.value)} aria-label={`Escribe ${name} para confirmar`} placeholder={`Escribe ${name}`} autoFocus className="h-9 w-40 rounded-md border border-input bg-transparent px-3" />
      )}
      <Button className={cn("font-bold", danger && "bg-bad text-white hover:bg-bad/90")} disabled={busy || locked} onClick={accept}>
        Sí, {label.toLowerCase()}
      </Button>
      <Button variant="ghost" onClick={onClose}>No</Button>
    </div>
  );
}

/** Nada escribe en un ambiente con un solo clic. */
export function Confirm(props: Props) {
  const [asking, setAsking] = useState(false);
  if (asking) return <Question {...props} onClose={() => setAsking(false)} />;
  return (
    <Button className={cn("mt-2 rounded-full font-bold", props.danger && "border-2 border-bad bg-transparent text-bad hover:bg-bad/10")} disabled={props.busy} onClick={() => setAsking(true)}>
      {props.label}
    </Button>
  );
}
