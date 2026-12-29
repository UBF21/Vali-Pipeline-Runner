import { ChevronsDownUp, ChevronsUpDown } from "lucide-react";
import { useState } from "react";

import { Button } from "@/components/ui/button";
import { fold } from "@/lib/fold";
import type { Stage } from "@/lib/run";

import { MetroMap } from "./MetroMap";

interface Props {
  stages: Stage[];
  selected: string | null;
  now: number;
  onSelect: (name: string) => void;
}

/** El mapa, plegando lo terminado cuando son muchos. Tocar la estación agrupada los abre. */
export function FoldedMap({ stages, onSelect, ...props }: Props) {
  const [expanded, setExpanded] = useState(false);
  const folded = fold(stages);
  const shown = expanded ? stages : folded.stages;
  const isGroup = (name: string) => !stages.some((s) => s.name === name);
  return (
    <>
      {folded.folded.length > 0 && (
        <Button variant="ghost" size="sm" className="ml-12" onClick={() => setExpanded(!expanded)}>
          {expanded ? <ChevronsDownUp /> : <ChevronsUpDown />}
          {expanded ? "Plegar los terminados" : `Ver los ${folded.folded.length} terminados`}
        </Button>
      )}
      <MetroMap {...props} stages={shown} onSelect={(name) => (isGroup(name) ? setExpanded(true) : onSelect(name))} />
    </>
  );
}
