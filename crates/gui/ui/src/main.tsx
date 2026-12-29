import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { App } from "./App";
import { TooltipProvider } from "./components/ui/tooltip";
import "./index.css";
import { loadBridge } from "./lib/bridge";

const root = createRoot(document.getElementById("root")!);
void loadBridge().then((bridge) =>
  root.render(
    <StrictMode>
      <TooltipProvider>
        <App bridge={bridge} />
      </TooltipProvider>
    </StrictMode>,
  ),
);
