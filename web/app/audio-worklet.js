// Low-latency stereo PCM capture processor for Taktlicht Web.
// Buffers ~512 stereo frames (~10.6 ms at 48 kHz) and transfers interleaved f32 PCM
// to the main thread with zero copies so taktlicht-dsp receives clean audio.

class TaktlichtPcmProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this._chunkFrames = 512;
    this._buf = new Float32Array(this._chunkFrames * 2);
    this._writeFrames = 0;
  }

  process(inputs) {
    const input = inputs[0];
    if (!input || input.length === 0) {
      return true;
    }
    const ch0 = input[0];
    if (!ch0 || ch0.length === 0) {
      return true;
    }
    const ch1 = input.length > 1 && input[1] && input[1].length === ch0.length ? input[1] : ch0;
    const frames = ch0.length;

    let offset = 0;
    while (offset < frames) {
      const space = this._chunkFrames - this._writeFrames;
      const take = Math.min(space, frames - offset);
      let dst = this._writeFrames * 2;
      for (let i = 0; i < take; i++) {
        this._buf[dst++] = ch0[offset + i];
        this._buf[dst++] = ch1[offset + i];
      }
      this._writeFrames += take;
      offset += take;

      if (this._writeFrames >= this._chunkFrames) {
        const out = this._buf;
        this.port.postMessage(out, [out.buffer]);
        this._buf = new Float32Array(this._chunkFrames * 2);
        this._writeFrames = 0;
      }
    }

    return true;
  }
}

registerProcessor('taktlicht-pcm-processor', TaktlichtPcmProcessor);
