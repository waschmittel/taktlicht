import init, { WebTaktlichtEngine, taktlicht_catalog_json } from './pkg/taktlicht_web.js';
import { WebAudioCapture } from './audio.js';

const STORAGE_KEY = 'taktlicht.web.config.v1';
const HUD_IDLE_MS = 3000;

const $ = (id) => document.getElementById(id);

const DEFAULT_PREFS = {
  visualizer: '00',
  palette: 'studio',
  display: 'oled',
  groove: 'house',
  vuBands: 24,
  gainDb: 0,
  autoLevelMic: true,
  autoCycleMode: 'off', // 'off' | 'timer' | 'track-change'
  autoCycleMinutes: 3,
  cycleMask: 0x01ffffff,
  cyclePalettes: false,
  micDeviceId: '',
};

function loadPrefs() {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { ...DEFAULT_PREFS };
    return { ...DEFAULT_PREFS, ...JSON.parse(raw) };
  } catch {
    return { ...DEFAULT_PREFS };
  }
}

function savePrefs(prefs) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(prefs));
  } catch {
    // ignore storage quota errors
  }
}

let toastTimer = null;
function showToast(message, isError = false) {
  const el = $('toast');
  el.textContent = message;
  el.classList.toggle('error', isError);
  el.classList.add('visible');
  el.title = isError ? 'Click to dismiss' : '';
  el.onclick = isError ? () => el.classList.remove('visible') : null;
  if (toastTimer) clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.remove('visible'), isError ? 10000 : 2400);
}

// Keep screen awake on iOS/iPadOS 16.4+ and desktop browsers while visualizing
let wakeLockSentinel = null;
async function requestWakeLock() {
  if (!('wakeLock' in navigator) || document.visibilityState !== 'visible') return;
  try {
    wakeLockSentinel = await navigator.wakeLock.request('screen');
    wakeLockSentinel.addEventListener('release', () => {
      wakeLockSentinel = null;
    });
  } catch {
    // ignore wake lock denials (e.g. Low Power Mode)
  }
}

function registerServiceWorker() {
  if ('serviceWorker' in navigator && window.isSecureContext) {
    navigator.serviceWorker.register('./sw.js', { scope: './' }).catch(() => {});
  }
}

function isStandalonePwa() {
  return (
    window.navigator.standalone === true ||
    window.matchMedia('(display-mode: standalone)').matches ||
    window.matchMedia('(display-mode: fullscreen)').matches
  );
}

function viewportSize() {
  const vv = window.visualViewport;
  const w = Math.max(1, Math.round(vv ? vv.width : window.innerWidth));
  const h = Math.max(1, Math.round(vv ? vv.height : window.innerHeight));
  return { w, h };
}

async function main() {
  registerServiceWorker();

  const bootOverlay = $('boot-overlay');
  const bootStatus = $('boot-status');
  const canvas = $('taktlicht-canvas');

  // Hide fullscreen button in standalone Home Screen PWA mode or browsers without Fullscreen API (iPhone Safari)
  if (isStandalonePwa() || !document.documentElement.requestFullscreen) {
    $('btn-fullscreen').classList.add('hidden');
  }

  try {
    await init();
  } catch (err) {
    bootStatus.textContent =
      'Could not load Taktlicht WebAssembly module. Run ./scripts/build-web.sh first, then serve web/ over HTTP.';
    console.error('WASM init failed:', err);
    return;
  }

  const catalog = JSON.parse(taktlicht_catalog_json());
  const prefs = loadPrefs();

  const dpr = Math.max(1, Math.min(window.devicePixelRatio || 1, 3));
  const { w: initW, h: initH } = viewportSize();
  const physW = Math.max(1, Math.floor(initW * dpr));
  const physH = Math.max(1, Math.floor(initH * dpr));
  canvas.width = physW;
  canvas.height = physH;

  let engine;
  try {
    engine = await WebTaktlichtEngine.create(canvas, physW, physH, dpr, Date.now() / 1000);
  } catch (err) {
    bootStatus.textContent =
      'Could not initialize WebGPU or WebGL2 on this browser. Please enable hardware acceleration or try a modern browser.';
    console.error('Engine creation failed:', err);
    return;
  }

  $('backend-badge').textContent = `WASM · ${engine.backend_name()}`;

  // Apply persisted preferences
  engine.set_visualizer(prefs.visualizer);
  engine.set_palette(prefs.palette);
  engine.set_display(prefs.display);
  engine.set_groove(prefs.groove);
  engine.set_vu_bands(prefs.vuBands);
  engine.set_cycle_mask(prefs.cycleMask);
  engine.set_cycle_palettes(prefs.cyclePalettes);
  applyAutoCycle(engine, prefs);
  engine.set_demo_mode(true);

  let settingsOpen = false;
  let hudTimer = null;
  let latestMeter = 0;

  const audio = new WebAudioCapture({
    onPcm: (pcm, channels, sampleRate) => {
      engine.push_pcm(pcm, channels, sampleRate);
    },
    onStateChange: ({ mode, label }) => {
      engine.set_demo_mode(mode === 'demo');
      if (mode === 'demo') {
        latestMeter = 0;
        $('cfg-level-fill').style.width = '0%';
      }
      syncAudioUi(mode, label);
      refreshMicDevices();
    },
    onError: (msg) => {
      showToast(msg, true);
    },
    onLevel: ({ meter }) => {
      latestMeter = meter;
      if (settingsOpen) {
        $('cfg-level-fill').style.width = `${Math.round(meter * 100)}%`;
      }
    },
  });
  audio.setGainDb(prefs.gainDb);
  audio.setAutoLevel(prefs.autoLevelMic);

  if (!WebAudioCapture.supportsSystemAudio()) {
    $('btn-system').classList.add('hidden');
    $('cfg-btn-system').disabled = true;
    $('cfg-btn-system').title = 'System/tab audio capture is only supported on desktop Chromium browsers';
  }

  function applyAutoCycle(eng, p) {
    if (p.autoCycleMode === 'timer') {
      eng.set_auto_cycle_track_change(false);
      eng.set_auto_cycle_secs(Math.max(1, Number(p.autoCycleMinutes) || 1) * 60);
    } else if (p.autoCycleMode === 'track-change') {
      eng.set_auto_cycle_secs(0);
      eng.set_auto_cycle_track_change(true);
    } else {
      eng.set_auto_cycle_secs(0);
      eng.set_auto_cycle_track_change(false);
    }
  }

  function showHud() {
    if (settingsOpen) return;
    $('hud').classList.add('visible');
    document.body.classList.remove('cursor-hidden');
    if (hudTimer) clearTimeout(hudTimer);
    hudTimer = setTimeout(() => {
      if (!settingsOpen) {
        $('hud').classList.remove('visible');
        document.body.classList.add('cursor-hidden');
      }
    }, HUD_IDLE_MS);
  }

  function setSettingsOpen(open) {
    settingsOpen = open;
    $('settings-backdrop').classList.toggle('open', open);
    if (open) {
      $('hud').classList.remove('visible');
      document.body.classList.remove('cursor-hidden');
      if (hudTimer) clearTimeout(hudTimer);
      refreshMicDevices();
      syncUiFromEngine();
    } else {
      showHud();
    }
  }

  function syncAudioUi(mode, label) {
    $('btn-mic').classList.toggle('active', mode === 'mic');
    $('btn-system').classList.toggle('active', mode === 'system');
    $('btn-demo').classList.toggle('active', mode === 'demo');
    $('cfg-btn-mic').classList.toggle('active', mode === 'mic');
    $('cfg-btn-system').classList.toggle('active', mode === 'system');
    $('cfg-btn-demo').classList.toggle('active', mode === 'demo');
    $('audio-status-label').textContent = label;
  }

  async function refreshMicDevices() {
    const select = $('cfg-mic-device');
    const devices = await audio.listMicrophones();
    const current = audio.deviceId || prefs.micDeviceId || '';
    select.innerHTML = '';
    const defOpt = document.createElement('option');
    defOpt.value = '';
    defOpt.textContent = 'Default Microphone';
    select.appendChild(defOpt);
    for (const d of devices) {
      const opt = document.createElement('option');
      opt.value = d.deviceId;
      opt.textContent = d.label;
      if (d.deviceId === current) opt.selected = true;
      select.appendChild(opt);
    }
  }

  function buildCatalogUi() {
    const grooveSel = $('cfg-groove');
    for (const g of catalog.grooves) {
      const opt = document.createElement('option');
      opt.value = g.id;
      opt.textContent = g.name;
      grooveSel.appendChild(opt);
    }

    const displaySel = $('cfg-display');
    for (const d of catalog.displays) {
      const opt = document.createElement('option');
      opt.value = d.id;
      opt.textContent = d.name;
      displaySel.appendChild(opt);
    }

    const palGrid = $('cfg-palettes');
    for (const p of catalog.palettes) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'palette-card';
      btn.dataset.paletteId = p.id;
      btn.innerHTML = `
        <span>${p.name}</span>
        <span class="swatches">
          <span class="swatch" style="background:${p.low}"></span>
          <span class="swatch" style="background:${p.mid}"></span>
          <span class="swatch" style="background:${p.high}"></span>
          <span class="swatch" style="background:${p.secondary}"></span>
        </span>
      `;
      btn.addEventListener('click', () => {
        engine.set_palette(p.id);
        prefs.palette = p.id;
        savePrefs(prefs);
        syncUiFromEngine();
      });
      palGrid.appendChild(btn);
    }

    const visHost = $('cfg-visualizers');
    const byCat = new Map();
    for (const v of catalog.visualizers) {
      if (!byCat.has(v.category)) byCat.set(v.category, []);
      byCat.get(v.category).push(v);
    }

    for (const [category, items] of byCat.entries()) {
      const wrap = document.createElement('div');
      wrap.className = 'vis-category';
      const label = document.createElement('div');
      label.className = 'vis-category-label';
      label.textContent = category;
      wrap.appendChild(label);

      const grid = document.createElement('div');
      grid.className = 'vis-grid';

      for (const v of items) {
        const item = document.createElement('div');
        item.className = 'vis-item';
        item.dataset.visCode = v.code;

        const cb = document.createElement('input');
        cb.type = 'checkbox';
        cb.dataset.visBit = String(v.bit);
        cb.title = 'Include in auto-cycle';
        cb.addEventListener('change', () => {
          let nextMask = prefs.cycleMask;
          if (cb.checked) {
            nextMask |= v.bit;
          } else {
            const candidate = nextMask & ~v.bit;
            if (candidate !== 0) {
              nextMask = candidate;
            } else {
              cb.checked = true;
              return;
            }
          }
          prefs.cycleMask = nextMask;
          engine.set_cycle_mask(nextMask);
          savePrefs(prefs);
        });

        const pick = document.createElement('button');
        pick.type = 'button';
        pick.className = 'vis-pick-btn';
        pick.innerHTML = `<span class="vis-code">#${v.code}</span>${v.name}`;
        pick.addEventListener('click', () => {
          engine.set_visualizer(v.code);
          prefs.visualizer = v.code;
          savePrefs(prefs);
          syncUiFromEngine();
        });

        item.appendChild(cb);
        item.appendChild(pick);
        grid.appendChild(item);
      }

      wrap.appendChild(grid);
      visHost.appendChild(wrap);
    }
  }

  function formatGainDb(db) {
    const n = Math.round(Number(db) || 0);
    return n > 0 ? `+${n} dB` : `${n} dB`;
  }

  function syncUiFromEngine() {
    const st = JSON.parse(engine.state_json());
    $('hud-vis-name').textContent = `#${st.visualizer} ${st.visualizerName}`;
    $('hud-palette-name').textContent = st.paletteName;
    $('hud-display-name').textContent = st.displayName;

    $('cfg-groove').value = st.groove;
    $('cfg-display').value = st.display;
    $('cfg-bands').value = String(st.vuBands);
    $('cfg-bands-val').textContent = String(st.vuBands);
    $('cfg-gain').value = String(prefs.gainDb);
    $('cfg-gain-val').textContent = formatGainDb(prefs.gainDb);
    $('cfg-auto-level').checked = Boolean(prefs.autoLevelMic);
    $('cfg-level-fill').style.width = `${Math.round(latestMeter * 100)}%`;
    $('cfg-autocycle-mode').value = prefs.autoCycleMode;
    $('cfg-autocycle-mins').value = String(prefs.autoCycleMinutes);
    $('cfg-autocycle-mins').disabled = prefs.autoCycleMode !== 'timer';
    $('cfg-cycle-palettes').checked = Boolean(st.cyclePalettes);

    for (const el of document.querySelectorAll('.palette-card')) {
      el.classList.toggle('selected', el.dataset.paletteId === st.palette);
    }
    for (const el of document.querySelectorAll('.vis-item')) {
      el.classList.toggle('selected', el.dataset.visCode === st.visualizer);
      const cb = el.querySelector('input[type="checkbox"]');
      if (cb) {
        const bit = Number(cb.dataset.visBit);
        cb.checked = (st.cycleMask & bit) !== 0;
      }
    }
  }

  buildCatalogUi();
  syncUiFromEngine();
  syncAudioUi('demo', 'Built-in Demo');

  async function activateMic() {
    requestWakeLock();
    const ok = await audio.startMicrophone(prefs.micDeviceId);
    if (ok) {
      prefs.micDeviceId = audio.deviceId;
      savePrefs(prefs);
      showToast(`Listening to ${audio.label}`);
    }
  }

  async function activateSystemAudio() {
    requestWakeLock();
    const ok = await audio.startSystemAudio();
    if (ok) {
      showToast(`Capturing ${audio.label}`);
    }
  }

  async function activateDemo() {
    requestWakeLock();
    await audio.startDemo();
    showToast('Switched to Built-in Demo');
  }

  $('btn-mic').addEventListener('click', activateMic);
  $('cfg-btn-mic').addEventListener('click', activateMic);
  $('btn-system').addEventListener('click', activateSystemAudio);
  $('cfg-btn-system').addEventListener('click', activateSystemAudio);
  $('btn-demo').addEventListener('click', activateDemo);
  $('cfg-btn-demo').addEventListener('click', activateDemo);

  $('btn-prev').addEventListener('click', () => {
    engine.prev_visualizer();
    const st = JSON.parse(engine.state_json());
    prefs.visualizer = st.visualizer;
    savePrefs(prefs);
    syncUiFromEngine();
    showHud();
  });

  $('btn-next').addEventListener('click', () => {
    engine.next_visualizer();
    const st = JSON.parse(engine.state_json());
    prefs.visualizer = st.visualizer;
    savePrefs(prefs);
    syncUiFromEngine();
    showHud();
  });

  $('btn-fullscreen').addEventListener('click', toggleFullscreen);
  $('btn-settings').addEventListener('click', () => setSettingsOpen(true));
  $('btn-close-settings').addEventListener('click', () => setSettingsOpen(false));
  $('settings-backdrop').addEventListener('click', (ev) => {
    if (ev.target === $('settings-backdrop')) setSettingsOpen(false);
  });

  $('cfg-mic-device').addEventListener('change', async (ev) => {
    prefs.micDeviceId = ev.target.value;
    savePrefs(prefs);
    if (audio.mode === 'mic') {
      await activateMic();
    }
  });

  $('cfg-gain').addEventListener('input', (ev) => {
    prefs.gainDb = Number(ev.target.value) || 0;
    audio.setGainDb(prefs.gainDb);
    $('cfg-gain-val').textContent = formatGainDb(prefs.gainDb);
    savePrefs(prefs);
  });

  $('cfg-auto-level').addEventListener('change', (ev) => {
    prefs.autoLevelMic = Boolean(ev.target.checked);
    audio.setAutoLevel(prefs.autoLevelMic);
    savePrefs(prefs);
  });

  $('cfg-groove').addEventListener('change', (ev) => {
    prefs.groove = ev.target.value;
    engine.set_groove(prefs.groove);
    savePrefs(prefs);
    syncUiFromEngine();
  });

  $('cfg-display').addEventListener('change', (ev) => {
    prefs.display = ev.target.value;
    engine.set_display(prefs.display);
    savePrefs(prefs);
    syncUiFromEngine();
  });

  $('cfg-bands').addEventListener('input', (ev) => {
    prefs.vuBands = Number(ev.target.value) || 24;
    engine.set_vu_bands(prefs.vuBands);
    $('cfg-bands-val').textContent = String(prefs.vuBands);
    savePrefs(prefs);
  });

  $('cfg-autocycle-mode').addEventListener('change', (ev) => {
    prefs.autoCycleMode = ev.target.value;
    applyAutoCycle(engine, prefs);
    savePrefs(prefs);
    syncUiFromEngine();
  });

  $('cfg-autocycle-mins').addEventListener('change', (ev) => {
    prefs.autoCycleMinutes = Math.max(1, Math.min(1440, Number(ev.target.value) || 1));
    applyAutoCycle(engine, prefs);
    savePrefs(prefs);
    syncUiFromEngine();
  });

  $('cfg-cycle-palettes').addEventListener('change', (ev) => {
    prefs.cyclePalettes = Boolean(ev.target.checked);
    engine.set_cycle_palettes(prefs.cyclePalettes);
    savePrefs(prefs);
  });

  $('cfg-mask-all').addEventListener('click', () => {
    prefs.cycleMask = catalog.masks.all;
    engine.set_cycle_mask(prefs.cycleMask);
    savePrefs(prefs);
    syncUiFromEngine();
  });
  $('cfg-mask-audio').addEventListener('click', () => {
    prefs.cycleMask = catalog.masks.audioOnly;
    engine.set_cycle_mask(prefs.cycleMask);
    savePrefs(prefs);
    syncUiFromEngine();
  });
  $('cfg-mask-clocks').addEventListener('click', () => {
    prefs.cycleMask = catalog.masks.clocks;
    engine.set_cycle_mask(prefs.cycleMask);
    savePrefs(prefs);
    syncUiFromEngine();
  });

  function toggleFullscreen() {
    if (!document.fullscreenElement) {
      document.documentElement.requestFullscreen?.().catch(() => {});
    } else {
      document.exitFullscreen?.().catch(() => {});
    }
  }

  window.addEventListener('keydown', (ev) => {
    if (ev.target instanceof HTMLInputElement || ev.target instanceof HTMLSelectElement) {
      if (ev.key === 'Escape') {
        setSettingsOpen(false);
      }
      return;
    }

    if (ev.key === 'Escape') {
      if (settingsOpen) {
        setSettingsOpen(false);
      }
      return;
    }

    if (ev.key === 'o' || ev.key === 'O' || ev.key === ',') {
      ev.preventDefault();
      setSettingsOpen(!settingsOpen);
      return;
    }

    if (settingsOpen) return;

    switch (ev.key) {
      case 'ArrowRight':
        ev.preventDefault();
        engine.next_visualizer();
        break;
      case 'ArrowLeft':
        ev.preventDefault();
        engine.prev_visualizer();
        break;
      case 'c':
        engine.next_palette();
        break;
      case 'C':
        engine.prev_palette();
        break;
      case 'd':
      case 'D':
        engine.next_display();
        break;
      case 'a':
      case 'A': {
        const order = ['off', 'timer', 'track-change'];
        const nextIdx = (order.indexOf(prefs.autoCycleMode) + 1) % order.length;
        prefs.autoCycleMode = order[nextIdx];
        applyAutoCycle(engine, prefs);
        const label =
          prefs.autoCycleMode === 'off'
            ? 'Auto-cycle: Off'
            : prefs.autoCycleMode === 'timer'
              ? `Auto-cycle: Every ${prefs.autoCycleMinutes}m`
              : 'Auto-cycle: On Song Change';
        showToast(label);
        break;
      }
      case 'g':
      case 'G':
        if (audio.mode === 'demo') {
          engine.next_groove();
          const st = JSON.parse(engine.state_json());
          prefs.groove = st.groove;
          showToast(`Demo Groove: ${st.grooveName}`);
        }
        break;
      case 'f':
      case 'F':
        toggleFullscreen();
        return;
      case ' ': {
        ev.preventDefault();
        const st = JSON.parse(engine.state_json());
        engine.set_paused(!st.paused);
        showToast(!st.paused ? 'Paused' : 'Resumed');
        return;
      }
      default:
        return;
    }

    const st = JSON.parse(engine.state_json());
    prefs.visualizer = st.visualizer;
    prefs.palette = st.palette;
    prefs.display = st.display;
    savePrefs(prefs);
    syncUiFromEngine();
    showHud();
  });

  window.addEventListener('mousemove', showHud, { passive: true });
  canvas.addEventListener('click', () => {
    requestWakeLock();
    showHud();
  });

  // Touch gestures for iPhone/iPad: swipe left/right = visualizer, double-tap = cycle display look
  let touchStartX = null;
  let lastTapMs = 0;
  canvas.addEventListener(
    'touchstart',
    (ev) => {
      requestWakeLock();
      if (ev.touches.length === 1) {
        touchStartX = ev.touches[0].clientX;
      }
    },
    { passive: true }
  );
  canvas.addEventListener(
    'touchend',
    (ev) => {
      if (touchStartX === null || ev.changedTouches.length !== 1) return;
      const dx = ev.changedTouches[0].clientX - touchStartX;
      touchStartX = null;
      if (Math.abs(dx) > 48) {
        if (dx < 0) engine.next_visualizer();
        else engine.prev_visualizer();
        const st = JSON.parse(engine.state_json());
        prefs.visualizer = st.visualizer;
        savePrefs(prefs);
        syncUiFromEngine();
      } else {
        const now = performance.now();
        if (now - lastTapMs < 300) {
          engine.next_display();
          const st = JSON.parse(engine.state_json());
          prefs.display = st.display;
          savePrefs(prefs);
          syncUiFromEngine();
          showToast(`Display: ${st.displayName}`);
          lastTapMs = 0;
        } else {
          lastTapMs = now;
        }
      }
      showHud();
    },
    { passive: true }
  );

  // DPR-aware resize (handles desktop window resize + iPad/iPhone orientation & visualViewport changes)
  function handleResize() {
    const nextDpr = Math.max(1, Math.min(window.devicePixelRatio || 1, 3));
    const { w, h } = viewportSize();
    const nextW = Math.max(1, Math.floor(w * nextDpr));
    const nextH = Math.max(1, Math.floor(h * nextDpr));
    canvas.width = nextW;
    canvas.height = nextH;
    engine.resize(nextW, nextH, nextDpr);
  }
  window.addEventListener('resize', handleResize);
  window.addEventListener('orientationchange', () => setTimeout(handleResize, 120));
  window.visualViewport?.addEventListener('resize', handleResize);

  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') {
      requestWakeLock();
    }
  });
  requestWakeLock();

  bootOverlay.classList.add('hidden');
  showHud();

  let lastTs = performance.now();
  function frame(ts) {
    const dt = Math.min(0.05, Math.max(0.001, (ts - lastTs) / 1000));
    lastTs = ts;

    const now = new Date();
    const cycled = engine.render_frame(
      dt,
      now.getTime() / 1000,
      now.getHours(),
      now.getMinutes()
    );
    if (cycled) {
      const st = JSON.parse(engine.state_json());
      prefs.visualizer = st.visualizer;
      prefs.palette = st.palette;
      savePrefs(prefs);
      syncUiFromEngine();
    }

    requestAnimationFrame(frame);
  }
  requestAnimationFrame(frame);
}

main();
