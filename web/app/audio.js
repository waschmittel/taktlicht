// Web Audio capture manager for Taktlicht Web:
// - Microphone input (getUserMedia with voice DSP disabled for clean music response)
// - System / Tab audio capture (getDisplayMedia with systemAudio: "include")
// - Built-in Demo mode (stops capture stream so browser mic/share indicator clears)

export class WebAudioCapture {
  constructor({ onPcm, onStateChange, onError, onLevel }) {
    this._onPcm = onPcm;
    this._onStateChange = onStateChange;
    this._onError = onError;
    this._onLevel = onLevel || null;

    this._mode = 'demo'; // 'demo' | 'mic' | 'system'
    this._deviceId = '';
    this._label = 'Built-in Demo';
    this._stream = null;
    this._ctx = null;
    this._source = null;
    this._hpf = null;
    this._node = null;
    this._silentGain = null;

    this._gainDb = 0; // -6 dB .. +30 dB manual trim
    this._autoLevel = true; // music-safe mic auto-leveler (mic mode only)
    this._envRms = 0.04;
    this._smoothAutoGain = 4.0;
  }

  get mode() {
    return this._mode;
  }

  get label() {
    return this._label;
  }

  get deviceId() {
    return this._deviceId;
  }

  setGainDb(db) {
    this._gainDb = Math.max(-6, Math.min(30, Number(db) || 0));
  }

  setAutoLevel(enabled) {
    this._autoLevel = Boolean(enabled);
  }

  static supportsMic() {
    return Boolean(navigator.mediaDevices && navigator.mediaDevices.getUserMedia);
  }

  static supportsSystemAudio() {
    return Boolean(navigator.mediaDevices && navigator.mediaDevices.getDisplayMedia);
  }

  async listMicrophones() {
    if (!navigator.mediaDevices || !navigator.mediaDevices.enumerateDevices) {
      return [];
    }
    try {
      const devices = await navigator.mediaDevices.enumerateDevices();
      return devices
        .filter((d) => d.kind === 'audioinput')
        .map((d, idx) => ({
          deviceId: d.deviceId,
          label: d.label || `Microphone ${idx + 1}`,
        }));
    } catch {
      return [];
    }
  }

  async stop() {
    if (this._node) {
      try {
        if (this._node.port) {
          this._node.port.onmessage = null;
        }
        this._node.onaudioprocess = null;
        this._node.disconnect();
      } catch {
        // ignore teardown errors
      }
      this._node = null;
    }
    if (this._hpf) {
      try {
        this._hpf.disconnect();
      } catch {
        // ignore
      }
      this._hpf = null;
    }
    if (this._source) {
      try {
        this._source.disconnect();
      } catch {
        // ignore
      }
      this._source = null;
    }
    if (this._silentGain) {
      try {
        this._silentGain.disconnect();
      } catch {
        // ignore
      }
      this._silentGain = null;
    }
    if (this._stream) {
      for (const track of this._stream.getTracks()) {
        track.onended = null;
        try {
          track.stop();
        } catch {
          // ignore
        }
      }
      this._stream = null;
    }
    if (this._ctx) {
      try {
        await this._ctx.close();
      } catch {
        // ignore
      }
      this._ctx = null;
    }
  }

  async startDemo() {
    await this.stop();
    this._mode = 'demo';
    this._label = 'Built-in Demo';
    this._onStateChange({ mode: this._mode, label: this._label });
  }

  async startMicrophone(deviceId = this._deviceId) {
    if (!WebAudioCapture.supportsMic()) {
      const msg = window.isSecureContext
        ? 'Microphone capture is not supported in this browser.'
        : 'Microphone access requires HTTPS or http://localhost.';
      this._onError(msg);
      return false;
    }

    const audioConstraints = {
      echoCancellation: false,
      noiseSuppression: false,
      autoGainControl: false,
      channelCount: { ideal: 2 },
    };
    if (deviceId) {
      audioConstraints.deviceId = { exact: deviceId };
    }

    let stream;
    try {
      stream = await navigator.mediaDevices.getUserMedia({
        audio: audioConstraints,
        video: false,
      });
    } catch (err) {
      // Retry without exact deviceId if a previously saved device was unplugged.
      if (deviceId && (err.name === 'OverconstrainedError' || err.name === 'NotFoundError')) {
        try {
          delete audioConstraints.deviceId;
          stream = await navigator.mediaDevices.getUserMedia({
            audio: audioConstraints,
            video: false,
          });
          deviceId = '';
        } catch (retryErr) {
          this._onError(formatAudioError('Microphone', retryErr));
          return false;
        }
      } else {
        this._onError(formatAudioError('Microphone', err));
        return false;
      }
    }

    const audioTrack = stream.getAudioTracks()[0];
    if (!audioTrack) {
      for (const t of stream.getTracks()) t.stop();
      this._onError('No audio track returned by microphone.');
      return false;
    }

    await this.stop();
    this._deviceId = audioTrack.getSettings?.().deviceId || deviceId || '';
    const label = audioTrack.label || 'Microphone';
    return this._attachStream(stream, 'mic', label);
  }

  async startSystemAudio() {
    if (!WebAudioCapture.supportsSystemAudio()) {
      const msg = window.isSecureContext
        ? 'System/tab audio capture is not supported in this browser. Try Chrome, Edge, or Brave on desktop.'
        : 'System audio capture requires HTTPS or http://localhost.';
      this._onError(msg);
      return false;
    }

    const ua = navigator.userAgent || '';
    const isSafari = /Safari/i.test(ua) && !/Chrome|Chromium|CriOS|Edg|OPR|Brave/i.test(ua);
    const isFirefox = /Firefox/i.test(ua);
    if (isSafari || isFirefox) {
      this._onError(
        `${isSafari ? 'Safari' : 'Firefox'} does not support system/tab audio capture via screen sharing. Use Chrome, Edge, or Brave — or select a loopback device (e.g. BlackHole) under Microphone.`
      );
      return false;
    }

    // Request display media with system/tab audio included while keeping local speaker playback unmuted.
    let stream;
    try {
      stream = await navigator.mediaDevices.getDisplayMedia({
        video: true,
        audio: {
          suppressLocalAudioPlayback: false,
          echoCancellation: false,
          noiseSuppression: false,
          autoGainControl: false,
        },
        systemAudio: 'include',
        selfBrowserSurface: 'exclude',
        preferCurrentTab: false,
      });
    } catch (err) {
      // Fallback with minimal spec constraints if a browser rejects extended display options.
      if (err && (err.name === 'TypeError' || err.name === 'OverconstrainedError')) {
        try {
          stream = await navigator.mediaDevices.getDisplayMedia({
            video: true,
            audio: true,
          });
        } catch (retryErr) {
          this._onError(formatAudioError('System audio', retryErr));
          return false;
        }
      } else {
        this._onError(formatAudioError('System audio', err));
        return false;
      }
    }

    const audioTracks = stream.getAudioTracks();
    if (audioTracks.length === 0) {
      const surface = stream.getVideoTracks()[0]?.getSettings?.().displaySurface || '';
      for (const t of stream.getTracks()) t.stop();
      this._onError(diagnoseMissingDisplayAudio(surface));
      return false;
    }

    await this.stop();
    const label = audioTracks[0].label || 'System / Tab Audio';
    return this._attachStream(stream, 'system', label);
  }

  async _attachStream(stream, mode, label) {
    try {
      const AudioCtx = window.AudioContext || window.webkitAudioContext;
      const ctx = new AudioCtx({ latencyHint: 'interactive' });
      if (ctx.state === 'suspended') {
        await ctx.resume();
      }

      const source = ctx.createMediaStreamSource(stream);
      const silentGain = ctx.createGain();
      silentGain.gain.value = 0;

      let node;
      if (ctx.audioWorklet) {
        await ctx.audioWorklet.addModule('./audio-worklet.js');
        node = new AudioWorkletNode(ctx, 'taktlicht-pcm-processor', {
          numberOfInputs: 1,
          numberOfOutputs: 1,
          channelCount: 2,
          channelCountMode: 'explicit',
        });
        node.port.onmessage = (ev) => {
          const pcm = ev.data;
          if (pcm instanceof Float32Array && pcm.length > 0) {
            this._deliverPcm(pcm, 2, ctx.sampleRate);
          }
        };
      } else {
        // Fallback for browsers without AudioWorklet
        node = ctx.createScriptProcessor(1024, 2, 2);
        node.onaudioprocess = (ev) => {
          const inBuf = ev.inputBuffer;
          const ch0 = inBuf.getChannelData(0);
          const ch1 = inBuf.numberOfChannels > 1 ? inBuf.getChannelData(1) : ch0;
          const interleaved = new Float32Array(ch0.length * 2);
          for (let i = 0; i < ch0.length; i++) {
            interleaved[i * 2] = ch0[i];
            interleaved[i * 2 + 1] = ch1[i];
          }
          this._deliverPcm(interleaved, 2, ctx.sampleRate);
        };
      }

      // 30 Hz high-pass filter in mic mode removes desk bumps, handling rumble, and AC hum
      let hpf = null;
      if (mode === 'mic' && typeof ctx.createBiquadFilter === 'function') {
        hpf = ctx.createBiquadFilter();
        hpf.type = 'highpass';
        hpf.frequency.value = 30;
        hpf.Q.value = 0.707;
        source.connect(hpf);
        hpf.connect(node);
      } else {
        source.connect(node);
      }
      node.connect(silentGain);
      silentGain.connect(ctx.destination);

      const handleEnded = () => {
        if (this._stream === stream) {
          this.startDemo();
          this._onError(
            mode === 'system'
              ? 'System audio sharing stopped. Switched back to Demo.'
              : 'Microphone disconnected. Switched back to Demo.'
          );
        }
      };
      for (const track of stream.getAudioTracks()) {
        track.onended = handleEnded;
      }

      this._stream = stream;
      this._ctx = ctx;
      this._source = source;
      this._hpf = hpf;
      this._node = node;
      this._silentGain = silentGain;
      this._mode = mode;
      this._label = label;
      this._envRms = 0.04;
      this._smoothAutoGain = 4.0;
      this._onStateChange({ mode, label });
      return true;
    } catch (err) {
      for (const t of stream.getTracks()) t.stop();
      await this.stop();
      this._onError(formatAudioError(mode === 'system' ? 'System audio' : 'Microphone', err));
      return false;
    }
  }

  _deliverPcm(pcm, channels, sampleRate) {
    const manualGain = Math.pow(10, this._gainDb / 20);
    let totalGain = manualGain;

    if (this._mode === 'mic' && this._autoLevel) {
      let sumSq = 0;
      for (let i = 0; i < pcm.length; i++) {
        const s = pcm[i];
        sumSq += s * s;
      }
      const rms = Math.sqrt(sumSq / Math.max(1, pcm.length));
      const dt = pcm.length / Math.max(1, channels * sampleRate);

      // Slow music-safe envelope: fast attack (~80 ms) avoids clipping on sudden peaks,
      // slow release (~6.5 s) keeps quiet intros/breakdowns dynamic, and noise floor avoids boosting room hiss.
      const NOISE_FLOOR = 0.0018;
      const TARGET_RMS = 0.22;
      if (rms > this._envRms) {
        const a = 1 - Math.exp(-dt / 0.08);
        this._envRms += (rms - this._envRms) * a;
      } else if (rms > NOISE_FLOOR) {
        const a = 1 - Math.exp(-dt / 6.5);
        this._envRms += (rms - this._envRms) * a;
      }

      const targetAuto = Math.max(1.0, Math.min(22.0, TARGET_RMS / Math.max(this._envRms, 0.009)));
      const gAlpha = 1 - Math.exp(-dt / 0.12);
      this._smoothAutoGain += (targetAuto - this._smoothAutoGain) * gAlpha;

      // Smoothly taper auto-boost down to 1x in near-silence so room hiss stays pitch black
      const gateT = Math.max(0, Math.min(1, (rms - NOISE_FLOOR * 0.6) / (NOISE_FLOOR * 1.9)));
      const gate = gateT * gateT * (3 - 2 * gateT);
      const effectiveAuto = 1.0 + (this._smoothAutoGain - 1.0) * gate;
      totalGain = effectiveAuto * manualGain;
    }

    let postSumSq = 0;
    if (totalGain !== 1.0) {
      for (let i = 0; i < pcm.length; i++) {
        const v = Math.tanh(pcm[i] * totalGain);
        pcm[i] = v;
        postSumSq += v * v;
      }
    } else if (this._onLevel) {
      for (let i = 0; i < pcm.length; i++) {
        const v = pcm[i];
        postSumSq += v * v;
      }
    }

    if (this._onLevel) {
      const postRms = Math.sqrt(postSumSq / Math.max(1, pcm.length));
      const dbfs = 20 * Math.log10(Math.max(postRms, 1e-5));
      const meter = Math.max(0, Math.min(1, (dbfs + 54) / 50));
      const effectiveDb = 20 * Math.log10(Math.max(totalGain, 1e-3));
      this._onLevel({ meter, effectiveDb });
    }

    this._onPcm(pcm, channels, sampleRate);
  }
}

function diagnoseMissingDisplayAudio(surface) {
  const isMac = /Mac/i.test(navigator.platform || navigator.userAgent || '');
  const header =
    surface === 'window'
      ? 'No audio track was shared — Window capture does not include audio.'
      : surface === 'monitor'
        ? 'No audio track was shared from Entire Screen.'
        : surface === 'browser'
          ? 'No audio track was shared from the Browser Tab.'
          : 'No audio track was shared.';

  if (isMac) {
    return (
      `${header}\n` +
      `• Browser: Chrome, Edge, or Brave required (Safari & Firefox do not support display audio).\n` +
      `• Browser Tab: turn on "Share tab audio" at the bottom of the picker.\n` +
      `• Entire Screen: turn on "Also share system audio" (Chrome 141+ on macOS 14.2+ with Screen & System Audio Recording permission).\n` +
      `• Window: macOS never includes audio for single-window capture.\n` +
      `• Alternative: route system audio via BlackHole and select it under Microphone.`
    );
  }

  return (
    `${header}\n` +
    `• Browser: Chrome, Edge, or Brave required (Safari & Firefox do not support display audio).\n` +
    `• Browser Tab: turn on "Share tab audio" at the bottom of the picker.\n` +
    `• Entire Screen: turn on "Also share system audio" in the picker (Window capture does not include audio).`
  );
}

function formatAudioError(sourceName, err) {
  if (!err) return `${sourceName} capture failed.`;
  if (err.name === 'NotAllowedError') {
    return `${sourceName} permission was dismissed or denied.`;
  }
  if (err.name === 'NotFoundError') {
    return `No ${sourceName.toLowerCase()} device was found.`;
  }
  if (err.name === 'NotReadableError') {
    return `${sourceName} is currently in use by another app.`;
  }
  return `${sourceName} error: ${err.message || err.name || String(err)}`;
}
