import { AnimatePresence, motion } from "motion/react";
import { useState } from "react";

import { stageIcon } from "@/lib/status";
import { type Slot, slots } from "@/lib/track";

const RING = "relative flex size-9 items-center justify-center rounded-full border-2 border-rail bg-background text-muted-foreground";

function Group({ slot }: { slot: Slot & { items: string[] } }) {
  const [open, setOpen] = useState(false);
  return (
    <span className="relative flex flex-col items-center gap-1" onMouseEnter={() => setOpen(true)} onMouseLeave={() => setOpen(false)}>
      <button type="button" onClick={() => setOpen(!open)} aria-expanded={open} aria-label={slot.name} className="relative">
        {[2, 1].map((i) => (
          <motion.span key={i} className="absolute inset-0 rounded-full border-2 border-rail" animate={{ x: [0, i * 5, 0], opacity: [0.3, 0.8, 0.3] }} transition={{ duration: 2.4, repeat: Infinity, delay: i * 0.2 }} />
        ))}
        <span className={`${RING} text-xs font-bold`}>+{slot.items.length}</span>
      </button>
      <span className="text-center text-xs">{slot.name}</span>
      <AnimatePresence>
        {open && (
          <motion.ul role="tooltip" className="scroll-thin absolute right-0 bottom-full z-10 m-0 mb-1 max-h-72 w-60 list-none overflow-auto rounded-xl border border-border bg-background p-3 shadow-lg" initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }}>
            {slot.items.map((name) => <li key={name} className="py-1 text-xs">{name}</li>)}
          </motion.ul>
        )}
      </AnimatePresence>
    </span>
  );
}

function Step({ name }: { name: string }) {
  const Icon = stageIcon(name);
  return (
    <span className="flex flex-col items-center gap-1">
      <span className={RING}><Icon size={16} /></span>
      <span className="max-w-28 truncate text-center text-xs">{name}</span>
    </span>
  );
}

/** Los stages que recorre un despliegue, en orden. */
export function Trip({ steps }: { steps: string[] }) {
  if (!steps.length) return <p className="px-12 py-3 text-muted-foreground">Este ambiente no tiene nada que desplegar.</p>;
  return (
    <section aria-label="El trayecto" className="flex items-center gap-8 border-y border-border px-12 py-4">
      <h3 className="m-0 shrink-0 text-base font-bold">El trayecto</h3>
      <div className="relative flex flex-1 justify-between">
        <span className="absolute top-[17px] right-8 left-8 h-1 rounded-full bg-rail" aria-hidden="true" />
        {slots(steps).map((slot) => (slot.items ? <Group key={slot.name} slot={{ ...slot, items: slot.items }} /> : <Step key={slot.name} name={slot.name} />))}
      </div>
    </section>
  );
}
