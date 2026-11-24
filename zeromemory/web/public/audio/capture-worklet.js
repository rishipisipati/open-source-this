// Mic capture AudioWorklet (ws-protocol.md section 2): downsample the context rate to 16 kHz mono
// with a box (moving-average) anti-alias filter, convert to PCM16 LE, post 20 ms frames
// (320 samples = 640 bytes) to the main thread as transferable ArrayBuffers.
// Served from /audio/ as a plain file so the CSP (script-src 'self') allows addModule().
/* global sampleRate, registerProcessor, AudioWorkletProcessor */
const OUT_RATE = 16000;
const FRAME = 320;

class CaptureProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.ratio = sampleRate / OUT_RATE;
    this.phase = 0;
    this.acc = 0;
    this.cnt = 0;
    this.frame = new Int16Array(FRAME);
    this.fill = 0;
    this.on = true;
    this.port.onmessage = (e) => {
      if (e.data && e.data.type === 'stop') this.on = false;
    };
  }

  process(inputs) {
    if (!this.on) return false;
    const ch = inputs[0] && inputs[0][0];
    if (!ch) return true;
    for (let i = 0; i < ch.length; i++) {
      this.acc += ch[i];
      this.cnt++;
      this.phase += 1;
      if (this.phase >= this.ratio) {
        this.phase -= this.ratio;
        let v = this.acc / this.cnt;
        this.acc = 0;
        this.cnt = 0;
        v = v < -1 ? -1 : v > 1 ? 1 : v;
        this.frame[this.fill++] = v < 0 ? v * 0x8000 : v * 0x7fff;
        if (this.fill === FRAME) {
          const out = this.frame.buffer;
          this.port.postMessage(out, [out]);
          this.frame = new Int16Array(FRAME);
          this.fill = 0;
        }
      }
    }
    return true;
  }
}

registerProcessor('zm-capture', CaptureProcessor);
