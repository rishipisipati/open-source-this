// Voice preview: fetches the fixed sentence as WAV and plays it through Web Audio (no media element,
// so the CSP needs no blob: media source). One preview at a time, app-wide.
import { api, ApiError, unwrap } from './api/client';

class Preview {
  /** Voice id currently loading or playing. */
  playing = $state<number | null>(null);
  loading = $state(false);
  private ctx: AudioContext | null = null;
  private src: AudioBufferSourceNode | null = null;
  private seq = 0;

  async toggle(voiceId: number, expressiveness?: number): Promise<void> {
    if (this.playing === voiceId) {
      this.stop();
      return;
    }
    this.stop();
    const my = ++this.seq;
    this.playing = voiceId;
    this.loading = true;
    try {
      const ctx = (this.ctx ??= new AudioContext());
      void ctx.resume().catch(() => {});
      const buf = await unwrap(
        api.GET('/api/voices/{id}/preview', {
          params: { path: { id: voiceId }, query: expressiveness == null ? {} : { expressiveness } },
          parseAs: 'arrayBuffer',
        }),
      );
      if (my !== this.seq) return;
      const audio = await ctx.decodeAudioData(buf as unknown as ArrayBuffer);
      if (my !== this.seq) return;
      const src = ctx.createBufferSource();
      src.buffer = audio;
      src.connect(ctx.destination);
      src.onended = () => {
        if (this.src === src) this.stop();
      };
      this.src = src;
      this.loading = false;
      src.start();
    } catch (e) {
      if (my === this.seq) this.stop();
      if (e instanceof ApiError) throw e;
      throw new Error('That preview could not be played.');
    }
  }

  stop() {
    this.seq++;
    try {
      this.src?.stop();
    } catch {
      /* not started */
    }
    this.src?.disconnect();
    this.src = null;
    this.playing = null;
    this.loading = false;
  }

  /** Release the audio context (route change). */
  dispose() {
    this.stop();
    const c = this.ctx;
    this.ctx = null;
    if (c) void c.close().catch(() => {});
  }
}
export const preview = new Preview();
