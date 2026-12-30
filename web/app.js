(() => {
  'use strict';

  const GRID_W = 128;
  const GRID_H = 72;
  const GRID_BYTES = GRID_W * GRID_H * 4;

  const FNV_OFFSET = 14695981039346656037n;
  const FNV_PRIME = 1099511628211n;
  const U64_MASK = (1n << 64n) - 1n;

  function toHex64(val) {
    return '0x' + BigInt.asUintN(64, val).toString(16).padStart(16, '0');
  }

  function formatBytes(n) {
    return `${(n / 1024).toFixed(1)} KB`;
  }

  function median(values) {
    const sorted = values.slice().sort((a, b) => a - b);
    return sorted[Math.floor(sorted.length / 2)];
  }

  function mean(values) {
    return values.reduce((acc, v) => acc + v, 0) / Math.max(1, values.length);
  }

  // Deterministic splitmix64 PRNG matching crates/ferroheme-cli/src/workloads.rs
  class Rng {
    constructor(seed) {
      this.state = BigInt.asUintN(64, BigInt(seed) + 0x9e3779b97f4a7c15n);
    }
    nextU64() {
      this.state = BigInt.asUintN(64, this.state + 0x9e3779b97f4a7c15n);
      let z = this.state;
      z = BigInt.asUintN(64, (z ^ (z >> 30n)) * 0xbf58476d1ce4e5b9n);
      z = BigInt.asUintN(64, (z ^ (z >> 27n)) * 0x94d049bb133111ebn);
      return BigInt.asUintN(64, z ^ (z >> 31n));
    }
    range(upper) {
      return Number(this.nextU64() % BigInt(upper));
    }
  }

  function fnv1aFeed(h, bytes, start, end) {
    let acc = h;
    for (let i = start; i < end; i++) {
      acc = BigInt.asUintN(64, (acc ^ BigInt(bytes[i])) * FNV_PRIME);
    }
    return acc;
  }

  class WasmKernelHost {
    constructor(label, instance, rawBytes) {
      this.label = label;
      this.exports = instance.exports;
      this.rawBytes = rawBytes;
      this.memory = this.exports.memory;
      this.alloc = this.exports.blood_alloc || this.exports.fh_alloc;
      this.free = this.exports.blood_free || this.exports.fh_free;
      if (typeof this.alloc !== 'function' || typeof this.free !== 'function') {
        throw new Error(`[${label}] missing alloc/free exports`);
      }
      if (typeof this.exports.__wasm_call_ctors === 'function') {
        this.exports.__wasm_call_ctors();
      }
      this.simSrcPtr = 0;
      this.simDstPtr = 0;
      this.simSize = 0;
    }

    static async load(label, url) {
      const resp = await fetch(url);
      if (!resp.ok) {
        throw new Error(`Failed to fetch ${url}: HTTP ${resp.status}`);
      }
      const buf = await resp.arrayBuffer();
      const { instance } = await WebAssembly.instantiate(buf, {});
      return new WasmKernelHost(label, instance, buf.byteLength);
    }

    ensureSimBuffers(size) {
      if (this.simSize === size && this.simSrcPtr !== 0 && this.simDstPtr !== 0) {
        return;
      }
      if (this.simSrcPtr !== 0) this.free(this.simSrcPtr, this.simSize);
      if (this.simDstPtr !== 0) this.free(this.simDstPtr, this.simSize);
      this.simSrcPtr = this.alloc(size, 16) >>> 0;
      this.simDstPtr = this.alloc(size, 16) >>> 0;
      if (this.simSrcPtr === 0 || this.simDstPtr === 0) {
        throw new Error(`[${this.label}] Wasm allocator returned NULL for ${size} B`);
      }
      this.simSize = size;
    }

    stepSim(srcBytes, width, height, tick, outBuf) {
      const size = srcBytes.length;
      this.ensureSimBuffers(size);
      // Refresh typed-array view on every access in case memory.grow() detached an older buffer.
      new Uint8Array(this.memory.buffer, this.simSrcPtr, size).set(srcBytes);
      const t0 = performance.now();
      const digest = this.exports.fh_hemocorrode_step(
        this.simSrcPtr,
        size,
        this.simDstPtr,
        size,
        width,
        height,
        tick,
      );
      const ms = performance.now() - t0;
      outBuf.set(new Uint8Array(this.memory.buffer, this.simDstPtr, size));
      return { digest: BigInt.asUintN(64, digest), ms };
    }

    callWithFreshBuffers(fnName, srcBytes, dstLen, extraArgs) {
      const srcLen = srcBytes.length;
      const srcPtr = srcLen > 0 ? this.alloc(srcLen, 16) >>> 0 : 0;
      const dstPtr = dstLen > 0 ? this.alloc(dstLen, 16) >>> 0 : 0;
      if ((srcLen > 0 && srcPtr === 0) || (dstLen > 0 && dstPtr === 0)) {
        throw new Error(`[${this.label}] alloc failed during ${fnName}`);
      }
      if (srcLen > 0) {
        new Uint8Array(this.memory.buffer, srcPtr, srcLen).set(srcBytes);
      }
      if (dstLen > 0) {
        new Uint8Array(this.memory.buffer, dstPtr, dstLen).fill(0);
      }
      const digest = this.exports[fnName](srcPtr, srcLen, dstPtr, dstLen, ...extraArgs);
      if (dstLen > 0) this.free(dstPtr, dstLen);
      if (srcLen > 0) this.free(srcPtr, srcLen);
      return BigInt.asUintN(64, digest);
    }
  }

  // Scene preset generators over [heme, oxygen, iron, rust]
  function buildPreset(name) {
    const buf = new Uint8Array(GRID_BYTES);
    const cy = GRID_H / 2;

    for (let y = 0; y < GRID_H; y++) {
      for (let x = 0; x < GRID_W; x++) {
        const idx = (y * GRID_W + x) * 4;
        let heme = 8;
        let oxy = 25;
        let iron = 225;
        let rust = 6;

        if (name === 'artery') {
          const wave = Math.sin((x * 3) / 14) * (GRID_H * 0.14);
          const dist = Math.abs(y - cy - wave);
          const half = GRID_H * 0.28;
          if (dist < half) {
            heme = x < GRID_W / 3 ? 235 : 165;
            oxy = x < GRID_W / 3 ? 230 : 170;
            const baffle = (x === 48 || x === 88) && dist > half * 0.42;
            iron = baffle ? 225 : 12;
            rust = baffle ? 14 : 2;
          } else if (dist < half + 3.0) {
            heme = 65;
            oxy = 155;
            iron = 240;
            rust = 14;
          }
        } else if (name === 'stenosis') {
          const nx = (x - GRID_W * 0.5) / (GRID_W * 0.16);
          const pinch = Math.exp(-nx * nx) * (GRID_H * 0.22);
          const half = Math.max(4.5, GRID_H * 0.34 - pinch);
          const dist = Math.abs(y - cy);
          if (dist < half) {
            heme = x < GRID_W * 0.4 ? 240 : 155;
            oxy = x < GRID_W * 0.4 ? 235 : 165;
            iron = 10;
            rust = 2;
          } else if (dist < half + 4.0) {
            heme = 55;
            oxy = 175;
            iron = 245;
            rust = Math.abs(x - GRID_W * 0.5) < 12 ? 42 : 12;
          }
        } else if (name === 'bifurcation') {
          const splitX = GRID_W * 0.42;
          let inLumen = false;
          let nearWall = false;
          if (x < splitX) {
            const d = Math.abs(y - cy);
            inLumen = d < 12;
            nearWall = !inLumen && d < 15.5;
          } else {
            const t = (x - splitX) / (GRID_W - splitX);
            const offset = 4 + t * 18;
            const dTop = Math.abs(y - (cy - offset));
            const dBot = Math.abs(y - (cy + offset));
            const d = Math.min(dTop, dBot);
            inLumen = d < 9;
            nearWall = !inLumen && d < 12.5;
          }
          if (inLumen) {
            heme = x < 30 ? 238 : 170;
            oxy = x < 30 ? 225 : 165;
            iron = 14;
            rust = 2;
          } else if (nearWall) {
            heme = 70;
            oxy = 160;
            iron = 242;
            rust = 14;
          }
        } else if (name === 'stent') {
          const dist = Math.abs(y - cy);
          if (dist < GRID_H * 0.34) {
            const diagA = (x + y) % 18;
            const diagB = (x - y + 256) % 18;
            const mesh = x > 26 && x < GRID_W - 22 && (diagA <= 1 || diagB <= 1);
            if (mesh) {
              heme = 48;
              oxy = 150;
              iron = 232;
              rust = 18;
            } else {
              heme = 215;
              oxy = 205;
              iron = 10;
              rust = 2;
            }
          } else if (dist < GRID_H * 0.38) {
            heme = 60;
            oxy = 150;
            iron = 238;
            rust = 12;
          }
        }

        buf[idx] = heme;
        buf[idx + 1] = oxy;
        buf[idx + 2] = iron;
        buf[idx + 3] = rust;
      }
    }

    return buf;
  }

  function encodeFrame(kind, flags, reading, keyBytes, valBytes) {
    const out = new Uint8Array(16 + keyBytes.length + valBytes.length);
    out[0] = 0x46; // F
    out[1] = 0x48; // H
    out[2] = 0x30; // 0
    out[3] = 0x31; // 1
    out[4] = kind;
    out[5] = flags;
    out[6] = keyBytes.length & 0xff;
    out[7] = (keyBytes.length >> 8) & 0xff;
    out[8] = valBytes.length & 0xff;
    out[9] = (valBytes.length >> 8) & 0xff;
    out[10] = reading & 0xff;
    out[11] = (reading >> 8) & 0xff;

    let h = fnv1aFeed(FNV_OFFSET, out, 0, 12);
    h = fnv1aFeed(h, keyBytes, 0, keyBytes.length);
    h = fnv1aFeed(h, valBytes, 0, valBytes.length);
    const tag = Number(h & 0xffffffffn);
    out[12] = tag & 0xff;
    out[13] = (tag >>> 8) & 0xff;
    out[14] = (tag >>> 16) & 0xff;
    out[15] = (tag >>> 24) & 0xff;
    out.set(keyBytes, 16);
    out.set(valBytes, 16 + keyBytes.length);
    return out;
  }

  function generateBenchGrid(width, height, seed) {
    const rng = new Rng(BigInt(seed) ^ 0x1111aaaan);
    const buf = new Uint8Array(width * height * 4);
    for (let i = 0; i < width * height; i++) {
      const idx = i * 4;
      buf[idx] = Number(rng.nextU64() & 0xffn);
      buf[idx + 1] = Number(rng.nextU64() & 0xffn);
      buf[idx + 2] = Number(rng.nextU64() & 0xffn);
      buf[idx + 3] = Number(rng.nextU64() & 0x7fn);
    }
    return buf;
  }

  function generateBenchStream(records, seed) {
    const enc = new TextEncoder();
    const vessels = [
      'aorta.arch',
      'carotid.l',
      'carotid.r',
      'subclavian',
      'renal.l',
      'renal.r',
      'iliac.l',
      'iliac.r',
      'femoral.l',
      'radial.r',
    ].map((s) => enc.encode(s));
    const rng = new Rng(BigInt(seed) ^ 0x2222bbbbn);
    const chunks = [];
    let total = 0;

    for (let i = 0; i < records; i++) {
      if (i > 0 && rng.range(9) === 0) {
        const nLen = 1 + rng.range(6);
        const noise = new Uint8Array(nLen);
        for (let k = 0; k < nLen; k++) {
          const b = rng.range(255);
          noise[k] = b === 0x46 ? 0x5a : b;
        }
        chunks.push(noise);
        total += nLen;
      }
      const kind = 1 + rng.range(3);
      const flags = rng.range(10) === 0 ? 1 : 0;
      const reading = 20 + rng.range(640);
      const key = vessels[rng.range(vessels.length)];
      const pLen = 4 + rng.range(24);
      const payload = new Uint8Array(pLen);
      for (let k = 0; k < pLen; k++) {
        payload[k] = Number(rng.nextU64() & 0xffn);
      }
      const frame = encodeFrame(kind, flags, reading, key, payload);
      if (rng.range(13) === 0) frame[12] ^= 0x5a;
      chunks.push(frame);
      total += frame.length;
    }

    const stream = new Uint8Array(total);
    let off = 0;
    for (const c of chunks) {
      stream.set(c, off);
      off += c.length;
    }
    return stream;
  }

  function generateBenchGraph(nodeCount, edgeCount, seed) {
    const rng = new Rng(BigInt(seed) ^ 0x3333ccccn);
    const buf = new Uint8Array(edgeCount * 12);
    const view = new DataView(buf.buffer);
    let off = 0;
    for (let u = 0; u < nodeCount - 1; u++) {
      const cost = 1 + rng.range(25);
      view.setUint32(off, u, true);
      view.setUint32(off + 4, u + 1, true);
      view.setUint32(off + 8, cost, true);
      off += 12;
    }
    while (off < buf.length) {
      view.setUint32(off, rng.range(nodeCount), true);
      view.setUint32(off + 4, rng.range(nodeCount), true);
      view.setUint32(off + 8, 1 + rng.range(500), true);
      off += 12;
    }
    return buf;
  }

  function renderToImageData(imgData, bloodBuf, rustBuf, viewMode) {
    const data = imgData.data;
    const mid = GRID_W >> 1;

    for (let y = 0; y < GRID_H; y++) {
      for (let x = 0; x < GRID_W; x++) {
        const idx = (y * GRID_W + x) * 4;
        const src = viewMode === 'split' && x >= mid ? rustBuf : bloodBuf;
        const heme = src[idx];
        const oxy = src[idx + 1];
        const iron = src[idx + 2];
        const rust = src[idx + 3];

        if (viewMode === 'split' && x === mid) {
          data[idx] = 236;
          data[idx + 1] = 232;
          data[idx + 2] = 225;
          data[idx + 3] = 255;
          continue;
        }

        let r;
        let g;
        let b;
        if (viewMode === 'oxide') {
          const active = Math.min(255, (iron * oxy) >> 7);
          r = Math.min(255, rust * 1.4 + active * 0.55);
          g = Math.min(255, rust * 0.6 + active * 0.25);
          b = Math.min(255, iron * 0.35 + (heme >> 2));
        } else {
          // Physical blend: dark vessel bed + steel iron + arterial crimson + ferric rust ochre
          const h = heme / 255;
          const o = oxy / 255;
          const ir = iron / 255;
          const ru = rust / 255;

          r = 12 + h * (165 + 78 * o) + ir * 92 + ru * 212;
          g = 11 + h * (18 + 46 * o) + ir * 102 + ru * 94;
          b = 15 + h * (28 + 38 * o) + ir * 118 + ru * 26;
        }

        data[idx] = r > 255 ? 255 : r;
        data[idx + 1] = g > 255 ? 255 : g;
        data[idx + 2] = b > 255 ? 255 : b;
        data[idx + 3] = 255;
      }
    }
  }

  // Wire up DOM
  const canvas = document.getElementById('sim-canvas');
  const ctx = canvas.getContext('2d');
  const imgData = ctx.createImageData(GRID_W, GRID_H);

  const elParity = document.getElementById('parity-status');
  const elTick = document.getElementById('tick-counter');
  const elSizeBlood = document.getElementById('size-blood');
  const elSizeRust = document.getElementById('size-rust');
  const elDigestBlood = document.getElementById('digest-blood');
  const elDigestRust = document.getElementById('digest-rust');
  const elTimeBlood = document.getElementById('time-blood-ms');
  const elTimeRust = document.getElementById('time-rust-ms');
  const elStats = document.getElementById('channel-stats');
  const elSplitCap = document.getElementById('split-caption');

  const btnTogglePlay = document.getElementById('btn-toggle-play');
  const btnStepOnce = document.getElementById('btn-step-once');
  const btnReset = document.getElementById('btn-reset');
  const selPreset = document.getElementById('select-preset');
  const selBrush = document.getElementById('select-brush');
  const selViewMode = document.getElementById('select-view-mode');
  const btnRunBench = document.getElementById('btn-run-bench');
  const benchTbody = document.getElementById('bench-tbody');
  const benchNote = document.getElementById('bench-note');

  let bloodHost = null;
  let rustHost = null;
  let grid = buildPreset('artery');
  let bloodOut = new Uint8Array(GRID_BYTES);
  let rustOut = new Uint8Array(GRID_BYTES);
  let tick = 0;
  let verifiedFrames = 0;
  let running = true;
  let painting = false;
  let parityBroken = false;
  let smoothBloodMs = 0;
  let smoothRustMs = 0;

  function applyBrush(clientX, clientY) {
    const rect = canvas.getBoundingClientRect();
    const cx = Math.floor(((clientX - rect.left) / rect.width) * GRID_W);
    const cy = Math.floor(((clientY - rect.top) / rect.height) * GRID_H);
    const mode = selBrush.value;
    const radius = mode === 'iron' ? 3 : 5;
    const r2 = radius * radius;

    let vals;
    if (mode === 'blood') vals = [245, 240, 10, 0];
    else if (mode === 'iron') vals = [0, 10, 238, 6];
    else if (mode === 'rust') vals = [20, 40, 80, 210];
    else vals = [30, 60, 0, 0];

    for (let dy = -radius; dy <= radius; dy++) {
      for (let dx = -radius; dx <= radius; dx++) {
        if (dx * dx + dy * dy > r2) continue;
        const x = (cx + dx + GRID_W) % GRID_W;
        const y = (cy + dy + GRID_H) % GRID_H;
        const idx = (y * GRID_W + x) * 4;
        grid[idx] = vals[0];
        grid[idx + 1] = vals[1];
        grid[idx + 2] = vals[2];
        grid[idx + 3] = vals[3];
      }
    }
    if (!running) {
      renderToImageData(imgData, grid, grid, selViewMode.value);
      ctx.putImageData(imgData, 0, 0);
    }
  }

  canvas.addEventListener('pointerdown', (e) => {
    painting = true;
    canvas.setPointerCapture(e.pointerId);
    applyBrush(e.clientX, e.clientY);
  });
  canvas.addEventListener('pointermove', (e) => {
    if (painting) applyBrush(e.clientX, e.clientY);
  });
  canvas.addEventListener('pointerup', () => {
    painting = false;
  });
  canvas.addEventListener('pointercancel', () => {
    painting = false;
  });

  function updateChannelStats(buf) {
    let h = 0;
    let ir = 0;
    let ru = 0;
    const cells = GRID_W * GRID_H;
    for (let i = 0; i < buf.length; i += 4) {
      h += buf[i];
      ir += buf[i + 2];
      ru += buf[i + 3];
    }
    elStats.textContent = `heme ${Math.round(h / cells)} · iron ${Math.round(ir / cells)} · rust ${Math.round(ru / cells)}`;
  }

  function stepOnce() {
    if (!bloodHost || !rustHost) return;
    const bRes = bloodHost.stepSim(grid, GRID_W, GRID_H, tick, bloodOut);
    const rRes = rustHost.stepSim(grid, GRID_W, GRID_H, tick, rustOut);

    const exact = bRes.digest === rRes.digest;
    if (exact) {
      verifiedFrames += 1;
      parityBroken = false;
      elParity.textContent = `BIT-EXACT · ${verifiedFrames} frames verified`;
      elParity.className = 'status-label status-ok';
    } else {
      parityBroken = true;
      elParity.textContent = `MISMATCH AT TICK ${tick}`;
      elParity.className = 'status-label status-err';
    }

    smoothBloodMs = smoothBloodMs === 0 ? bRes.ms : smoothBloodMs * 0.85 + bRes.ms * 0.15;
    smoothRustMs = smoothRustMs === 0 ? rRes.ms : smoothRustMs * 0.85 + rRes.ms * 0.15;

    elTick.textContent = `tick ${tick}`;
    elDigestBlood.textContent = toHex64(bRes.digest);
    elDigestRust.textContent = toHex64(rRes.digest);
    elTimeBlood.textContent = `${smoothBloodMs.toFixed(2)} ms`;
    elTimeRust.textContent = `${smoothRustMs.toFixed(2)} ms`;

    renderToImageData(imgData, bloodOut, rustOut, selViewMode.value);
    ctx.putImageData(imgData, 0, 0);
    if (tick % 4 === 0) updateChannelStats(bloodOut);

    // Swap buffers for next tick
    const tmp = grid;
    grid = bloodOut;
    bloodOut = tmp;
    tick += 1;
  }

  function loop() {
    if (running && !parityBroken) {
      stepOnce();
    }
    requestAnimationFrame(loop);
  }

  function resetScene() {
    grid = buildPreset(selPreset.value);
    tick = 0;
    verifiedFrames = 0;
    parityBroken = false;
    smoothBloodMs = 0;
    smoothRustMs = 0;
    updateChannelStats(grid);
    if (!running) stepOnce();
  }

  btnTogglePlay.addEventListener('click', () => {
    running = !running;
    btnTogglePlay.textContent = running ? 'Pause' : 'Play';
  });
  btnStepOnce.addEventListener('click', () => {
    running = false;
    btnTogglePlay.textContent = 'Play';
    stepOnce();
  });
  btnReset.addEventListener('click', resetScene);
  selPreset.addEventListener('change', resetScene);
  selViewMode.addEventListener('change', () => {
    elSplitCap.classList.toggle('hidden', selViewMode.value !== 'split');
    renderToImageData(imgData, grid, rustOut, selViewMode.value);
    ctx.putImageData(imgData, 0, 0);
  });

  function timeKernel(host, fnName, src, dstLen, extraArgs, samplesCount, batch) {
    // Warmup call
    const digest = host.callWithFreshBuffers(fnName, src, dstLen, extraArgs);
    const samples = [];
    for (let i = 0; i < samplesCount; i++) {
      const t0 = performance.now();
      for (let b = 0; b < batch; b++) {
        host.callWithFreshBuffers(fnName, src, dstLen, extraArgs);
      }
      samples.push((performance.now() - t0) / batch);
    }
    return {
      digest,
      medMs: median(samples),
      meanMs: mean(samples),
    };
  }

  btnRunBench.addEventListener('click', () => {
    if (!bloodHost || !rustHost) return;
    btnRunBench.disabled = true;
    btnRunBench.textContent = 'Running...';

    // Yield one frame so disabled state paints cleanly.
    requestAnimationFrame(() => {
      try {
        const grid64 = generateBenchGrid(64, 32, 77);
        const stream256 = generateBenchStream(256, 77);
        const graph128 = generateBenchGraph(128, 768, 77);

        const cases = [
          {
            label: 'hemocorrode (64×32 grid, 200 runs)',
            fnName: 'fh_hemocorrode_step',
            src: grid64,
            dstLen: grid64.length,
            extra: [64, 32, 8],
            samples: 10,
            batch: 20,
          },
          {
            label: `veinwire (256 frames, ${stream256.length} B, 500 runs)`,
            fnName: 'fh_veinwire_scan',
            src: stream256,
            dstLen: 64,
            extra: [],
            samples: 10,
            batch: 50,
          },
          {
            label: 'stenosis (128 nodes, 768 edges, 300 runs)',
            fnName: 'fh_stenosis_route',
            src: graph128,
            dstLen: 128 * 4,
            extra: [128, 0],
            samples: 10,
            batch: 30,
          },
        ];

        benchTbody.innerHTML = '';
        let allOk = true;
        for (const c of cases) {
          const b = timeKernel(bloodHost, c.fnName, c.src, c.dstLen, c.extra, c.samples, c.batch);
          const r = timeKernel(rustHost, c.fnName, c.src, c.dstLen, c.extra, c.samples, c.batch);
          const match = b.digest === r.digest;
          if (!match) allOk = false;

          const tr = document.createElement('tr');
          tr.innerHTML = `
            <td>${c.label}</td>
            <td class="num">${b.medMs.toFixed(3)} ms / ${b.meanMs.toFixed(3)} ms</td>
            <td class="num">${r.medMs.toFixed(3)} ms / ${r.meanMs.toFixed(3)} ms</td>
            <td><span class="parity-chip ${match ? '' : 'mismatch'}">${match ? 'EXACT' : 'DIFF'} · ${toHex64(b.digest).slice(0, 12)}…</span></td>
          `;
          benchTbody.appendChild(tr);
        }

        benchNote.textContent = allOk
          ? `All 3 workloads matched bit-for-bit · raw sizes: blood-wasm ${bloodHost.rawBytes} B vs rust-wasm ${rustHost.rawBytes} B`
          : 'WARNING: Digest mismatch detected between Wasm modules.';
      } catch (err) {
        benchNote.textContent = `Benchmark error: ${err.message}`;
      } finally {
        btnRunBench.disabled = false;
        btnRunBench.textContent = 'Run Benchmarks';
      }
    });
  });

  async function init() {
    try {
      const [bHost, rHost] = await Promise.all([
        WasmKernelHost.load('blood-wasm', './ferroheme_blood.wasm'),
        WasmKernelHost.load('rust-wasm', './ferroheme_rust.wasm'),
      ]);
      bloodHost = bHost;
      rustHost = rHost;
      elSizeBlood.textContent = formatBytes(bloodHost.rawBytes);
      elSizeRust.textContent = formatBytes(rustHost.rawBytes);
      stepOnce();
      requestAnimationFrame(loop);
    } catch (err) {
      elParity.textContent = `LOAD ERROR: ${err.message}`;
      elParity.className = 'status-label status-err';
      console.error(err);
    }
  }

  init();
})();
