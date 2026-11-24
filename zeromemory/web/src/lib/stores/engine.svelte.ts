import { api, unwrap } from '../api/client';
import type { EngineMode } from '../api/types';

/** Engine mode for the top-bar chip. Loaded from /api/health; the Engines screen updates it on switch. */
class EngineChip {
  mode = $state<EngineMode | null>(null);
  async load() {
    try {
      const h = await unwrap(api.GET('/api/health'));
      this.mode = h.mode;
    } catch {
      this.mode = null;
    }
  }
  set(m: EngineMode) {
    this.mode = m;
  }
}
export const engineChip = new EngineChip();

export function modeLabel(m: EngineMode): string {
  return m === 'local' ? 'Local · Ollama' : 'Sim · no models';
}
