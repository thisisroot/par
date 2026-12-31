import { render } from "solid-js/web";
import "./styles/app.css";
import { applyCachedPaletteBeforePaint } from "./lib/color";
import { App } from "./App";
import { PopoverApp } from "./PopoverApp";

applyCachedPaletteBeforePaint();

const isPopover = new URLSearchParams(window.location.search).get("popover") === "1";
if (isPopover) {
  document.documentElement.dataset.popover = "true";
}

render(() => (isPopover ? <PopoverApp /> : <App />), document.getElementById("root")!);
