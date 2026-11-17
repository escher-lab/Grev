import { isTauri } from "@tauri-apps/api/core";
import { Engine } from "./client";
import { httpTransport } from "./http";
import { tauriTransport } from "./tauri";

export type * from "./bindings";
export { Engine, EngineError, type Transport, toEngineError } from "./client";

/** Reaches the engine the right way for where the interface is running. */
export function connectEngine(): Engine {
  return new Engine(isTauri() ? tauriTransport() : httpTransport());
}
