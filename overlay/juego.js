// mimic - datos del juego directo de tosu (antes lo hacía analisis.py en el servidor).
//
// Se conecta al WebSocket v2 de tosu, detecta cuándo juegas y cuándo llegas a resultados, y lo
// combina con la posición del lápiz que manda mimic.exe:
//   - notas del mapa sobre la tableta, reloj de la canción y hits al instante
//   - panel en vivo (zona usada y precisión de aim)
//   - resumen al terminar: mapa de calor, misses y diana; se guarda en mimic.exe (carpeta sesiones)
//
// Produce los mismos mensajes que antes llegaban por /events: session, notes, hits y clock.
(function () {
  'use strict';
  const STATE_PLAY = 2, STATE_RESULTS = 7;
  const CELL_MM = 1.0, SAMPLE_HZ = 120;

  // ---------------------------------------------------------------- dónde está cada cosa
  // Servido por mimic.exe (/, /overlay/...) o como contador de tosu (/mimic/...).
  const params = new URLSearchParams(location.search);
  const servedByMimic = location.pathname === '/' || location.pathname.startsWith('/overlay') || location.pathname.startsWith('/personalizar');
  const MIMIC = params.get('mimic') || (servedByMimic ? '' : 'http://127.0.0.1:7373');
  let tosuHost = '127.0.0.1:24050';
  // Archivos de tosu (.osu, fondo, skin): mismo origen si somos el contador; si no, por mimic.exe
  const tosuFiles = () => (servedByMimic ? MIMIC + '/tosu' : 'http://' + tosuHost);

  // ---------------------------------------------------------------- mapa (.osu)
  function sections(text) {
    const out = {}; let sec = null;
    for (let line of text.split(/\r?\n/)) {
      line = line.trim();
      if (line.startsWith('[') && line.endsWith(']')) { sec = line; out[sec] = out[sec] || []; continue; }
      if (!sec || !line || line.startsWith('//')) continue;
      out[sec].push(line);
    }
    return out;
  }
  function difficulty(sec) {
    const d = {};
    for (const l of sec['[Difficulty]'] || []) { const i = l.indexOf(':'); if (i > 0) { const v = parseFloat(l.slice(i + 1)); if (!isNaN(v)) d[l.slice(0, i).trim()] = v; } }
    return d;
  }
  // Objetos: [tiempo_ms, x, y, tipo] en píxeles osu! (512x384)
  function parseObjects(sec) {
    const objs = [];
    for (const l of sec['[HitObjects]'] || []) {
      const p = l.split(',');
      const x = parseFloat(p[0]), y = parseFloat(p[1]), t = Math.trunc(parseFloat(p[2])), typ = parseInt(p[3]);
      if ([x, y, t, typ].some(isNaN)) continue;
      objs.push([t, x, y, typ & 8 ? 'spinner' : typ & 2 ? 'slider' : 'circle']);
    }
    objs.sort((a, b) => a[0] - b[0]);
    return objs;
  }
  function bezier(pts, steps = 16) {
    const out = [];
    for (let i = 0; i <= steps; i++) {
      const t = i / steps, q = pts.map(p => [p[0], p[1]]);
      for (let k = q.length - 1; k > 0; k--) for (let j = 0; j < k; j++) q[j] = [q[j][0] + (q[j + 1][0] - q[j][0]) * t, q[j][1] + (q[j + 1][1] - q[j][1]) * t];
      out.push(q[0]);
    }
    return out;
  }
  // Arco de círculo que pasa por a, b, c (sliders 'P' de osu!)
  function arc(a, b, c, steps = 24) {
    const d = 2 * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]));
    if (Math.abs(d) < 1e-6) return [a, c];
    const sq = p => p[0] * p[0] + p[1] * p[1];
    const ux = (sq(a) * (b[1] - c[1]) + sq(b) * (c[1] - a[1]) + sq(c) * (a[1] - b[1])) / d;
    const uy = (sq(a) * (c[0] - b[0]) + sq(b) * (a[0] - c[0]) + sq(c) * (b[0] - a[0])) / d;
    const r = Math.hypot(a[0] - ux, a[1] - uy), TAU = 2 * Math.PI;
    const ang = p => Math.atan2(p[1] - uy, p[0] - ux);
    const t0 = ang(a), t1 = ang(c), tm = ang(b);
    const mod = v => ((v % TAU) + TAU) % TAU;
    const between = (x, s, e) => mod(x - s) <= mod(e - s);
    const sweep = between(tm, t0, t1) ? mod(t1 - t0) : -mod(t0 - t1);
    const out = [];
    for (let i = 0; i <= steps; i++) out.push([ux + r * Math.cos(t0 + sweep * i / steps), uy + r * Math.sin(t0 + sweep * i / steps)]);
    return out;
  }
  // Corta (o alarga) el camino a la longitud del slider
  function truncate(path, length) {
    if (!length || path.length < 2) return path;
    const out = [path[0]]; let acc = 0;
    for (let i = 0; i + 1 < path.length; i++) {
      const p = path[i], q = path[i + 1], seg = Math.hypot(q[0] - p[0], q[1] - p[1]);
      if (acc + seg >= length) { const f = seg ? (length - acc) / seg : 0; out.push([p[0] + (q[0] - p[0]) * f, p[1] + (q[1] - p[1]) * f]); return out; }
      acc += seg; out.push(q);
    }
    return out;
  }
  // Notas para dibujar en vivo: círculos, sliders (con su camino y duración) y spinners, más el AR
  function parseNotes(sec, mods) {
    const diff = difficulty(sec), timing = [];
    for (const l of sec['[TimingPoints]'] || []) {
      const p = l.split(','); const t = parseFloat(p[0]), b = parseFloat(p[1]);
      if (!isNaN(t) && !isNaN(b)) timing.push([t, b, p.length > 6 ? p[6].trim() !== '0' : true]);
    }
    timing.sort((a, b) => a[0] - b[0]);
    const sm = diff.SliderMultiplier ?? 1.4;
    let ar = diff.ApproachRate ?? diff.OverallDifficulty ?? 5;
    if (mods.includes('HR')) ar = Math.min(10, ar * 1.4);
    if (mods.includes('EZ')) ar *= 0.5;
    const preempt = ar < 5 ? 1200 + 600 * (5 - ar) / 5 : 1200 - 750 * (ar - 5) / 5;
    const fade = ar < 5 ? 800 + 400 * (5 - ar) / 5 : 800 - 500 * (ar - 5) / 5;
    const beatAt = t => {
      let bl = 500, sv = 1;
      for (const [tt, b, unin] of timing) {
        if (tt > t + 1) break;
        if (unin && b > 0) { bl = b; sv = 1; } else if (!unin && b < 0) sv = Math.max(0.1, Math.min(10, -100 / b));
      }
      return [bl, sv];
    };
    const notes = [];
    let comboNum = 0, comboIdx = -1, forceNew = true;
    for (const l of sec['[HitObjects]'] || []) {
      const p = l.split(',');
      const x = parseFloat(p[0]), y = parseFloat(p[1]), t = Math.trunc(parseFloat(p[2])), typ = parseInt(p[3]);
      if ([x, y, t, typ].some(isNaN)) continue;
      // Número de combo y color (bit 4 = combo nuevo, bits 4-6 = colores a saltear)
      if (typ & 4 || forceNew) { comboIdx += 1 + ((typ >> 4) & 7); comboNum = 0; }
      comboNum++;
      forceNew = !!(typ & 8); // después de un spinner empieza combo nuevo
      let n = null;
      if (typ & 8) {
        const end = Math.trunc(parseFloat(p[5]));
        n = { t, k: 'sp', end: isNaN(end) ? t : end, x, y };
      } else if (typ & 2 && p.length > 7) {
        const [kind, ...pts] = p[5].split('|');
        const ctrl = [[x, y]], slides = parseInt(p[6]), length = parseFloat(p[7]);
        let bad = isNaN(slides) || isNaN(length);
        for (const q of pts) { const [a, b] = q.split(':').map(parseFloat); if (isNaN(a) || isNaN(b)) bad = true; ctrl.push([a, b]); }
        if (bad) n = { t, k: 'c', x, y };
        else {
          let path;
          if (kind === 'P' && ctrl.length === 3) path = arc(...ctrl);
          else if (kind === 'B') {
            path = []; let seg = [ctrl[0]];
            for (const q of ctrl.slice(1)) {
              const last = seg[seg.length - 1];
              if (q[0] === last[0] && q[1] === last[1]) { path.push(...bezier(seg)); seg = [q]; } // punto repetido = otra curva
              else seg.push(q);
            }
            path.push(...bezier(seg));
          } else path = ctrl; // L, C (aprox. en línea) o P raro
          path = truncate(path, length);
          const [bl, sv] = beatAt(t);
          const dur = length / (sm * 100 * sv) * bl * slides;
          n = { t, k: 's', x, y, end: Math.trunc(t + dur), slides, path };
        }
      } else n = { t, k: 'c', x, y };
      n.n = comboNum; n.ci = Math.max(0, comboIdx);
      notes.push(n);
    }
    notes.sort((a, b) => a.t - b.t);
    return { notes, preempt, fade };
  }

  // ---------------------------------------------------------------- skin
  const SKIN_FILES = ['hitcircle', 'hitcircleoverlay', 'approachcircle', 'sliderb0', 'sliderb', 'sliderfollowcircle',
    'reversearrow', 'sliderstartcircle', 'sliderstartcircleoverlay', 'spinner-approachcircle'];
  const probe = url => new Promise(res => { const i = new Image(); i.onload = () => res(i.naturalWidth > 0); i.onerror = () => res(false); i.src = url; });
  // skin.ini (colores de combo, del slider, prefijo y solapamiento de los números) y qué imágenes tiene
  async function readSkin(name) {
    const base = tosuFiles() + '/files/skin/';
    const info = { skin: name, colors: [], sliderBorder: null, sliderTrack: null, prefix: 'default', overlap: -2, files: {} };
    let ini = '';
    try { const r = await fetch(base + 'skin.ini', { cache: 'no-store' }); if (r.ok) ini = await r.text(); } catch (e) { /* sin skin.ini */ }
    const combos = {}; let sec = null;
    for (let line of ini.replace(/^﻿/, '').split(/\r?\n/)) {
      line = line.split('//')[0].trim();
      if (line.startsWith('[')) { sec = line.toLowerCase(); continue; }
      const i = line.indexOf(':'); if (i < 0) continue;
      const k = line.slice(0, i).trim().toLowerCase(), v = line.slice(i + 1).trim();
      const rgb = () => v.replace(/ /g, '').split(',').slice(0, 3).map(c => parseInt(c));
      if (sec === '[colours]' && /^combo\d+$/.test(k)) combos[parseInt(k.slice(5))] = rgb();
      else if (sec === '[colours]' && k === 'sliderborder') info.sliderBorder = rgb();
      else if (sec === '[colours]' && k === 'slidertrackoverride') info.sliderTrack = rgb();
      else if (sec === '[fonts]' && k === 'hitcircleprefix') info.prefix = v.replace(/\\/g, '/');
      else if (sec === '[fonts]' && k === 'hitcircleoverlap') { const n = parseInt(v); if (!isNaN(n)) info.overlap = n; }
    }
    const keys = Object.keys(combos).map(Number).sort((a, b) => a - b);
    info.colors = keys.length ? keys.map(k => combos[k]) : [[255, 192, 0], [0, 202, 0], [18, 124, 255], [242, 24, 57]];
    const names = SKIN_FILES.concat([...Array(10).keys()].map(i => `${info.prefix}-${i}`));
    await Promise.all(names.map(async n => {
      for (const [cand, hd] of [[n + '@2x.png', true], [n + '.png', false]]) {
        const url = base + cand.split('/').map(encodeURIComponent).join('/');
        if (await probe(url)) { info.files[n] = { url, hd }; return; }
      }
    }));
    return info;
  }

  // ---------------------------------------------------------------- cuentas
  // Estrellas, BPM y CS/AR/OD/HP del mapa (con mods) según tosu v2: beatmap.stats
  function mapInfo(d) {
    const st = (d.beatmap || {}).stats || {};
    const num = v => (typeof v === 'number' ? v : null);
    const attr = k => { const a = st[k] || {}; const v = num(a.converted); return Math.round((v || num(a.original) || 0) * 10) / 10 || null; };
    const stars = st.stars || {}, bpm = st.bpm || {};
    const info = { stars: num(stars.total), bpm: num(bpm.common), bpmMin: num(bpm.min), bpmMax: num(bpm.max), cs: attr('cs'), ar: attr('ar'), od: attr('od'), hp: attr('hp') };
    if (info.stars) info.stars = Math.round(info.stars * 100) / 100;
    for (const k of Object.keys(info)) if (!info[k]) delete info[k];
    return info;
  }
  // Radio del círculo en píxeles osu! según CS (HR x1.3 hasta 10, EZ x0.5)
  function circleRadiusOsu(cs, mods) {
    if (mods.includes('HR')) cs = Math.min(10, cs * 1.3);
    if (mods.includes('EZ')) cs *= 0.5;
    return 54.4 - 4.48 * cs;
  }
  // osu! stable: el campo 512x384 ocupa el 80% del alto, centrado y 8 px osu! más abajo
  function playfieldToScreen(ox, oy, w, h, hr) {
    if (hr) oy = 384 - oy;
    const s = h / 480, x0 = (w - 512 * s) / 2, y0 = (h - 384 * s) / 2 + 8 * s;
    return [x0 + ox * s, y0 + oy * s];
  }
  // Pantalla (px del escritorio virtual) -> mm de la tableta, sin recortar al área
  function toTablet(cfg, sx, sy) {
    const a = cfg.area, sc = cfg.screen;
    const u = (sx - sc.x) / sc.w, v = (sy - sc.y) / sc.h;
    const lx = (u - 0.5) * a.w, ly = (v - 0.5) * a.h;
    const t = a.rot * Math.PI / 180, c = Math.cos(t), s = Math.sin(t);
    return [a.cx + c * lx + s * ly, a.cy - s * lx + c * ly];
  }
  const dist = (p, q) => Math.hypot(p[0] - q[0], p[1] - q[1]);
  const r2 = v => Math.round(v * 100) / 100;
  const pct = (v, p) => v[Math.min(v.length - 1, Math.max(0, Math.trunc(p * (v.length - 1))))];

  // ---------------------------------------------------------------- análisis
  const A = {
    emit: () => {}, cfg: null, primary: [0, 0], style: {},
    connected: false, gameState: null, last: null, clock: null, clockOff: null,
    recording: null, summary: null, show: false, showFailed: false, showUntil: 0,
    notes: null, live: null, skinKey: null, skin: null, vis: [false, false],
    mapCache: [null, null], ws: null, saving: !params.get('prueba') && window.top === window,
  };

  function songMs(now) {
    const c = A.clock; if (!c) return null;
    const [ms, t, rate, paused] = c;
    return paused ? ms : ms + ((now ?? Date.now()) - t) * rate;
  }
  function sessionPayload() {
    return { type: 'session', show: A.show, tosu: A.connected, jugando: A.vis[0], pantallaCompleta: A.vis[1], live: A.live,
      skin: A.skin ? A.skin.skin : null, skinInfo: A.skin, summary: A.show ? A.summary : null };
  }
  const changed = () => A.emit(sessionPayload());

  function connect() {
    if (A.cfgTosu === false) { setTimeout(connect, 2000); return; }
    let ws;
    try { ws = new WebSocket('ws://' + tosuHost + '/websocket/v2'); } catch (e) { setTimeout(connect, 3000); return; }
    A.ws = ws;
    ws.onopen = () => { A.connected = true; changed(); };
    ws.onmessage = ev => { try { onMessage(JSON.parse(ev.data)); } catch (e) { console.warn('[tosu]', e); } };
    ws.onclose = () => { A.ws = null; if (A.connected) { A.connected = false; changed(); } setTimeout(connect, 2500); };
    ws.onerror = () => { try { ws.close(); } catch (e) { /* ya cerrado */ } };
  }

  function onMessage(d) {
    const now = Date.now();
    const st = (d.state || {}).number;
    const bm = d.beatmap || {}, play = d.play || {};
    const live = (bm.time || {}).live;
    const rate = +(((play.mods || {}).rate) || 1);
    const paused = !!((d.game || {}).paused);
    if (live != null) {
      // tosu manda el tiempo cada ~150 ms con algo de retraso variable: se suaviza el desfase
      const inst = live - now * rate;
      let off = A.clockOff;
      if (paused || off == null || Math.abs(inst - off) > 120 || (A.clock && A.clock[2] !== rate)) off = inst;
      else off = off * 0.85 + inst * 0.15;
      A.clockOff = off;
      A.clock = [now * rate + off, now, rate, paused];
      if (A.recording) A.emit({ type: 'clock', ms: Math.round(A.clock[0] * 10) / 10, at: now, rate, paused });
    }
    A.last = d;
    const prev = A.gameState;
    A.gameState = st;
    // Skin que estás usando (para dibujar las notas con tus imágenes)
    const fo = d.folders || {}, skinKey = fo.skin || '';
    if (skinKey !== A.skinKey) {
      A.skinKey = skinKey; A.skin = null;
      if (skinKey) readSkin(skinKey).then(s => { if (A.skinKey === skinKey) { A.skin = s; changed(); } }).catch(() => {});
      changed();
    }
    // Para mostrar el overlay solo al jugar: si está jugando y si osu! está en pantalla completa
    const res = (d.settings || {}).resolution || {};
    const vis = [st === STATE_PLAY, !!res.fullscreen];
    if (vis[0] !== A.vis[0] || vis[1] !== A.vis[1]) { A.vis = vis; changed(); }

    const style = A.style || {};
    if (st === STATE_PLAY) {
      const hits = play.hits || {};
      if (play.failed) {
        // Pantalla de "fallaste": se arma el resumen y se muestra hasta reintentar o salir
        if (A.recording) { checkMisses(hits); finishRecording('fallada'); }
        A.showFailed = style.resumenAlFallar ?? true;
      } else {
        if (A.showFailed) { A.showFailed = false; A.recording = null; }
        if (!A.recording || restarted(hits, live)) startRecording(d);
        const r = A.recording;
        if (r) {
          const nh = { '300': +(hits['300'] || 0), '100': +(hits['100'] || 0), '50': +(hits['50'] || 0), '0': +(hits['0'] || 0) };
          if (JSON.stringify(nh) !== JSON.stringify(r.lastHitsN)) { r.lastHitsN = nh; A.emit({ type: 'hits', hits: nh }); }
          r.lastHits = hits;
          r.hitErrors = play.hitErrorArray || r.hitErrors;
          checkMisses(hits);
        }
      }
    } else {
      A.showFailed = false;
      if (prev === STATE_PLAY && A.recording) {
        if (st === STATE_RESULTS) finishRecording('completada');
        else {
          finishRecording('abandonada');
          const secs = +(style.segundosResumenAlSalir ?? 10) || 0;
          if (secs > 0 && A.summary) A.showUntil = now + secs * 1000;
        }
      }
    }
    let show = !!A.summary && (st === STATE_RESULTS || A.showFailed || now < A.showUntil);
    if (st === STATE_PLAY && !A.showFailed) show = false;
    if (show !== A.show) { A.show = show; changed(); }
  }

  function restarted(hits, live) {
    const r = A.recording;
    const judged = ['300', '100', '50', '0'].reduce((s, k) => s + +(hits[k] || 0), 0);
    // Reintento (Ctrl+R): los hits vuelven a 0 o el tiempo salta hacia atrás
    if (judged < r.judged) return true;
    if (live != null && r.lastLive != null && live + 2000 < r.lastLive) return true;
    r.lastLive = live;
    return false;
  }

  function startRecording(d) {
    const bm = d.beatmap || {}, play = d.play || {};
    const res = (d.settings || {}).resolution || {};
    let w, h;
    if (res.fullscreen ?? true) { w = res.widthFullscreen || res.width; h = res.heightFullscreen || res.height; }
    else { w = res.width; h = res.height; }
    const mods = ((play.mods || {}).name) || '';
    const key = (d.directPath || {}).beatmapFile || ((bm.checksum || '') + (bm.id || ''));
    const r = A.recording = {
      title: `${bm.artist || ''} - ${bm.title || ''} [${bm.version || ''}]`,
      mods, objects: [], cs: 4.0, hitErrors: [], screen: [w || 1920, h || 1080], hardRock: mods.includes('HR'),
      judged: 0, misses: 0, missEvents: [], samples: [], cfg: A.cfg, lastHits: {}, lastHitsN: null, lastLive: null,
      started: Date.now(), map: mapInfo(d), bgUrl: tosuFiles() + '/files/beatmap/background?v=' + encodeURIComponent(key),
    };
    console.log('[tosu] grabando:', r.title, mods);
    A.notes = null;
    A.emit({ type: 'notes', notes: null });
    // El .osu del mapa: objetos (para misses y diana) y notas en mm de la tableta (para verlas en vivo)
    const useMap = sec => {
      if (A.recording !== r) return;
      r.objects = parseObjects(sec);
      r.cs = difficulty(sec).CircleSize ?? 4.0;
      if (A.cfg) {
        try { A.notes = buildNotes(sec, mods, A.cfg, r.screen, r.cs); A.emit(A.notes); } catch (e) { console.warn('[tosu] notas:', e); }
      }
    };
    if (A.mapCache[0] === key && A.mapCache[1]) useMap(A.mapCache[1]);
    else fetch(tosuFiles() + '/files/beatmap/file?v=' + encodeURIComponent(key), { cache: 'no-store' })
      .then(x => (x.ok ? x.text() : Promise.reject(new Error('HTTP ' + x.status))))
      .then(t => { const sec = sections(t.replace(/^﻿/, '')); A.mapCache = [key, sec]; useMap(sec); })
      .catch(e => console.warn('[tosu] no pude leer el .osu del mapa (sin diana ni posición de los círculos):', e.message));
  }

  function proj(cfg, screen, hr) {
    const [sw, sh] = screen, [dx, dy] = A.primary;
    return (ox, oy) => { const [sx, sy] = playfieldToScreen(ox, oy, sw, sh, hr); return toTablet(cfg, sx + dx, sy + dy); };
  }

  function buildNotes(sec, mods, cfg, screen, cs) {
    const { notes, preempt, fade } = parseNotes(sec, mods);
    const P = proj(cfg, screen, mods.includes('HR'));
    const p2 = (x, y) => P(x, y).map(r2);
    const radOsu = circleRadiusOsu(cs, mods);
    const c0 = P(256, 192);
    const rad = (dist(c0, P(256 + radOsu, 192)) + dist(c0, P(256, 192 + radOsu))) / 2;
    const out = notes.map(n => {
      const o = { t: n.t, k: n.k, p: n.k !== 'sp' ? p2(n.x, n.y) : c0.map(r2) };
      if (n.end != null) o.e = n.end;
      if (n.n != null) { o.n = n.n; o.ci = n.ci; }
      if (n.k === 's') {
        o.s = n.slides;
        const step = Math.max(1, Math.floor(n.path.length / 40));
        const pts = n.path.filter((_, i) => i % step === 0);
        if ((n.path.length - 1) % step) pts.push(n.path[n.path.length - 1]);
        o.path = pts.map(([x, y]) => p2(x, y));
      }
      return o;
    });
    return { type: 'notes', notes: out, radiusMm: Math.round(rad * 1000) / 1000, preempt, fade };
  }

  function checkMisses(hits) {
    const r = A.recording;
    const judged = ['300', '100', '50', '0'].reduce((s, k) => s + +(hits[k] || 0), 0);
    const misses = +(hits['0'] || 0);
    if (misses > r.misses) {
      // El objeto recién juzgado es el número judged-1 (se juzgan en orden)
      for (let i = 0; i < misses - r.misses; i++) r.missEvents.push({ index: judged - 1 - i, song: songMs() });
    }
    r.judged = judged; r.misses = misses;
  }

  // Muestras del lápiz: el último dato de mimic.exe, guardado 120 veces por segundo con el tiempo de la canción
  let lastPen = null;
  function onPen(p) { lastPen = p; }
  setInterval(() => {
    const r = A.recording, p = lastPen;
    if (!r || A.gameState !== STATE_PLAY || !p || p.range === false) return;
    const ms = songMs(); if (ms == null) return;
    r.samples.push([ms, p.x, p.y, p.inside !== false]);
    if (r.samples.length > SAMPLE_HZ * 60 * 30) r.samples.shift(); // hasta 30 min
  }, 1000 / SAMPLE_HZ);

  // Posición del lápiz más cercana a ese momento de la canción (samples ordenadas por tiempo)
  function penAt(samples, ms) {
    if (!samples.length) return null;
    let lo = 0, hi = samples.length;
    while (lo < hi) { const m = (lo + hi) >> 1; if (samples[m][0] < ms) lo = m + 1; else hi = m; }
    let best = -1, bd = Infinity;
    for (const j of [lo - 1, lo]) if (j >= 0 && j < samples.length && Math.abs(samples[j][0] - ms) < bd) { bd = Math.abs(samples[j][0] - ms); best = j; }
    return bd > 250 ? null : samples[best];
  }

  // Autoplay, Cinema o una repetición: el lápiz no es el que jugó
  function notYours(mods, aim) {
    const pairs = new Set(); for (let i = 0; i < mods.length; i += 2) pairs.add(mods.slice(i, i + 2));
    if (pairs.has('AT') || pairs.has('CN')) return true;
    // En una repetición tu lápiz no sigue las notas: el error mediano queda muy lejos del círculo
    return !!(aim && aim.hits >= 20 && aim.medianMm > 3 * aim.radiusMm);
  }

  function buildAim(r, cfg, samples) {
    const objs = r.objects; if (!objs.length) return null;
    const P = proj(cfg, r.screen, r.hardRock);
    const radOsu = circleRadiusOsu(r.cs, r.mods), c0 = P(256, 192);
    const radMm = (dist(c0, P(256 + radOsu, 192)) + dist(c0, P(256, 192 + radOsu))) / 2;
    const missed = new Set(r.missEvents.map(e => e.index));
    const hitObjs = [];
    for (let i = 0; i < Math.min(r.judged, objs.length); i++) if (!missed.has(i) && objs[i][3] !== 'spinner') hitObjs.push(objs[i]);
    const errs = (r.hitErrors || []).filter(e => typeof e === 'number');
    const useErrs = errs.length === hitObjs.length;
    const pts = [];
    hitObjs.forEach(([t, ox, oy], j) => {
      const pen = penAt(samples, t + (useErrs ? errs[j] : 0)); // el momento real del click
      if (!pen) return;
      const [cx, cy] = P(ox, oy);
      pts.push([pen[1] - cx, pen[2] - cy]);
    });
    if (pts.length < 5) return null;
    const n = pts.length;
    const mx = pts.reduce((s, p) => s + p[0], 0) / n, my = pts.reduce((s, p) => s + p[1], 0) / n;
    const ds = pts.map(p => Math.hypot(p[0], p[1])).sort((a, b) => a - b);
    const spread = Math.sqrt(pts.reduce((s, p) => s + (p[0] - mx) ** 2 + (p[1] - my) ** 2, 0) / n);
    const step = Math.max(1, Math.floor(n / 800)); // como mucho ~800 puntos para la diana
    return {
      hits: n, radiusMm: r2(radMm), avgMm: r2(ds.reduce((s, v) => s + v, 0) / n), medianMm: r2(ds[n >> 1]),
      biasMm: [r2(mx), r2(my)], spreadMm: r2(spread),
      insidePct: Math.round(1000 * ds.filter(v => v <= radMm).length / n) / 10, timingUsed: useErrs,
      points: pts.filter((_, i) => i % step === 0).map(p => [Math.round(p[0] / radMm * 1000) / 1000, Math.round(p[1] / radMm * 1000) / 1000]),
    };
  }

  function buildLive(r) {
    const cfg = r.cfg || A.cfg;
    const h = r.lastHits || {};
    const mi = mapInfo(A.last || {}); if (Object.keys(mi).length) r.map = mi; // las estrellas pueden llegar después
    const live = { map: r.map || {}, title: r.title, mods: r.mods, live: true,
      hits: { '300': +(h['300'] || 0), '100': +(h['100'] || 0), '50': +(h['50'] || 0), '0': +(h['0'] || 0) },
      misses: [], usedPct: 0, aim: null, bg: r.bgUrl };
    const samples = r.samples;
    if (samples.length >= SAMPLE_HZ && cfg) {
      const xs = samples.map(p => p[1]).sort((a, b) => a - b), ys = samples.map(p => p[2]).sort((a, b) => a - b);
      const w = pct(xs, 0.975) - pct(xs, 0.025), hh = pct(ys, 0.975) - pct(ys, 0.025);
      live.usedPct = Math.round(1000 * w * hh / Math.max(1e-6, cfg.area.w * cfg.area.h)) / 10;
      live.aim = buildAim(r, cfg, samples);
      if (notYours(r.mods, live.aim)) { live.aim = null; live.ajeno = true; } // repetición/autoplay
    }
    return live;
  }

  function buildSummary(r) {
    const cfg = r.cfg || A.cfg;
    const samples = r.samples.slice().sort((a, b) => a[0] - b[0]);
    const cols = Math.max(1, Math.ceil(cfg.full.w / CELL_MM)), rows = Math.max(1, Math.ceil(cfg.full.h / CELL_MM));
    const grid = new Array(cols * rows).fill(0), xs = [], ys = [];
    for (const [, x, y] of samples) {
      const c = Math.trunc(x / CELL_MM), rr = Math.trunc(y / CELL_MM);
      if (x >= 0 && y >= 0 && c < cols && rr < rows) grid[rr * cols + c]++;
      xs.push(x); ys.push(y);
    }
    // Zona usada de verdad: donde está el 95% central del movimiento
    const sx = xs.slice().sort((a, b) => a - b), sy = ys.slice().sort((a, b) => a - b);
    const used = { x0: pct(sx, 0.025), x1: pct(sx, 0.975), y0: pct(sy, 0.025), y1: pct(sy, 0.975) };
    used.w = used.x1 - used.x0; used.h = used.y1 - used.y0;
    const center = { x: xs.reduce((s, v) => s + v, 0) / xs.length, y: ys.reduce((s, v) => s + v, 0) / ys.length };
    // Misses: dónde estaba el círculo y dónde estaba el lápiz
    const P = proj(cfg, r.screen, r.hardRock), objs = r.objects;
    const misses = r.missEvents.map(ev => {
      const item = { index: ev.index }; let pen;
      if (ev.index >= 0 && ev.index < objs.length) {
        const [t, ox, oy, kind] = objs[ev.index];
        item.kind = kind;
        if (kind !== 'spinner') item.obj = P(ox, oy).map(r2);
        pen = penAt(samples, t);
      } else pen = ev.song != null ? penAt(samples, ev.song) : null;
      if (pen) item.pen = [r2(pen[1]), r2(pen[2])];
      if (item.obj && item.pen) item.dist = r2(dist(item.obj, item.pen));
      return item;
    });
    const aim = buildAim(r, cfg, samples);
    const a = cfg.area, ds = misses.filter(m => m.dist != null).map(m => m.dist);
    const round2 = o => Object.fromEntries(Object.entries(o).map(([k, v]) => [k, r2(v)]));
    const d = new Date(), z = n => String(n).padStart(2, '0');
    return {
      title: r.title, mods: r.mods,
      date: `${d.getFullYear()}-${z(d.getMonth() + 1)}-${z(d.getDate())}T${z(d.getHours())}:${z(d.getMinutes())}:${z(d.getSeconds())}`,
      cellMm: CELL_MM, cols, rows, grid, max: grid.reduce((m, v) => Math.max(m, v), 0),
      used: round2(used), usedPct: Math.round(1000 * used.w * used.h / Math.max(1e-6, a.w * a.h)) / 10,
      center: round2(center), areaCenter: { x: a.cx, y: a.cy },
      misses, missDistAvg: ds.length ? r2(ds.reduce((s, v) => s + v, 0) / ds.length) : null,
      samples: samples.length, objects: objs.length, aim,
    };
  }

  function finishRecording(outcome) {
    const r = A.recording; A.recording = null;
    A.notes = null; A.emit({ type: 'notes', notes: null });
    A.live = null;
    if (!r || r.samples.length < SAMPLE_HZ || !(r.cfg || A.cfg)) { changed(); return; } // menos de 1 s jugado
    try {
      const s = buildSummary(r);
      if (notYours(r.mods, s.aim)) { console.log('[tosu] repetición o autoplay: no se guarda'); A.summary = null; changed(); return; }
      s.resultado = outcome;
      const h = r.lastHits || {};
      s.hits = { '300': +(h['300'] || 0), '100': +(h['100'] || 0), '50': +(h['50'] || 0), '0': +(h['0'] || 0) };
      s.map = r.map || {};
      s.bg = r.bgUrl; // se reemplaza por la copia guardada en sesiones/
      A.summary = s;
      if (A.saving) saveSession(s, r.bgUrl);
    } catch (e) { console.warn('[tosu] no pude armar el resumen:', e); A.summary = null; }
    changed();
  }

  function saveSession(s, bgUrl) {
    // mimic.exe guarda el resumen y copia el fondo del mapa desde tosu (no se repite si hay varios overlays)
    const bgPath = bgUrl && bgUrl.includes('/files/beatmap/') ? bgUrl.slice(bgUrl.indexOf('/files/beatmap/')) : null;
    fetch(MIMIC + '/api/sesion', { method: 'POST', headers: { 'Content-Type': 'application/json', 'X-Tablet-Tracker': '1' },
      body: JSON.stringify({ summary: s, bg: bgPath }) })
      .then(x => x.json()).then(j => { if (j.bg && A.summary === s) { s.bg = j.bg; changed(); } }).catch(() => {});
  }

  // Cada medio segundo, mientras juegas: datos del panel en vivo
  setInterval(() => {
    const r = A.recording;
    if (!r || A.gameState !== STATE_PLAY) { if (A.live) { A.live = null; changed(); } return; }
    try { A.live = buildLive(r); changed(); } catch (e) { console.warn('[tosu] datos en vivo:', e); }
  }, 500);

  window.MimicGame = {
    MIMIC,
    // index.html le pasa: a dónde mandar los mensajes, la config de mimic.exe y cada muestra del lápiz
    start(emit) { A.emit = emit; connect(); },
    setConfig(c) {
      A.cfg = c.config || null; A.style = c.style || {};
      if (c.primary) A.primary = c.primary;
      if (c.tosu && c.tosu !== tosuHost) { tosuHost = c.tosu; if (A.ws) A.ws.close(); }
      A.cfgTosu = c.tosuActivado !== false;
    },
    pen: onPen,
    // Para pruebas
    _internals: { parseNotes, parseObjects, sections, buildSummary, buildAim, toTablet, playfieldToScreen, A },
  };
})();
