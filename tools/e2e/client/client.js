// Minimal Magnup voice client for end-to-end media tests (tools/e2e).
//
// Speaks magnup/1 over WebSocket and drives one RTCPeerConnection the way the app does
// (app/lib/core/voice.dart): `voice.join` with caps ["queue"], four send-only lines in a
// fixed order (microphone, camera, screen, screen sound) with simulcast on the video lines,
// `voice.offer` with the line labels, server offers answered with `voice.answer` through
// one signalling queue, Opus DTX asked for by editing the server's SDP, a camera put on
// its line with replaceTrack and announced with `voice.media`, and `voice.layers` for each
// picture it shows. Every second it records getStats numbers for the test runner.
//
// Test-only knobs (not in the app): rewrite the server's candidate port (to put a network
// impairment relay in between), keep only TCP candidates, force TURN (relay only).

'use strict';

const E2E = (() => {
  const st = {
    ws: null,
    next: 0,
    waiting: new Map(),
    events: [],
    listeners: [],
    pc: null,
    room: null,
    me: null,
    queue: Promise.resolve(),
    lines: {},
    mic: null,
    cam: null,
    screen: null,
    senders: {},
    remote: {},
    statsLog: [],
    statsTimer: null,
    log: [],
    opts: {},
    iceServers: [],
    sentLayers: '',
    states: [],
    firstFrame: {},
    joinedAt: null,
  };

  function log(...a) {
    const line = `${(performance.now() / 1000).toFixed(2)} ${a.map((x) => (typeof x === 'string' ? x : JSON.stringify(x))).join(' ')}`;
    st.log.push(line);
    if (st.log.length > 2000) st.log.shift();
  }

  // ------------------------------------------------------------------ magnup/1

  function connect(url) {
    return new Promise((resolve, reject) => {
      const ws = new WebSocket(url);
      st.ws = ws;
      ws.onopen = () => resolve();
      ws.onerror = (e) => reject(new Error('ws error'));
      ws.onclose = () => log('ws closed');
      ws.onmessage = (m) => {
        const f = JSON.parse(m.data);
        if (f.re !== undefined) {
          const w = st.waiting.get(f.re);
          if (w) {
            st.waiting.delete(f.re);
            w(f);
          }
          return;
        }
        if (f.ev) onEvent(f.ev, f.d || {});
      };
    });
  }

  function req(m, p) {
    const id = ++st.next;
    return new Promise((resolve) => {
      st.waiting.set(id, resolve);
      st.ws.send(JSON.stringify({ id, m, p: p || {} }));
    });
  }

  async function ok(m, p) {
    const f = await req(m, p);
    if (!f.ok) throw new Error(`${m}: ${JSON.stringify(f.err)}`);
    return f.r;
  }

  function onEvent(ev, d) {
    if (!ev.startsWith('voice.speaking')) log('ev', ev, ev === 'voice.offer' ? { room: d.room, tracks: d.tracks } : d);
    st.events.push({ t: performance.now(), ev, d: ev === 'voice.offer' ? { room: d.room, tracks: d.tracks } : d });
    if (st.events.length > 3000) st.events.shift();
    if (ev === 'voice.offer') onServerOffer(d);
    for (const l of st.listeners) l(ev, d);
  }

  function waitEvent(name, pred, ms) {
    return new Promise((resolve, reject) => {
      const found = st.events.find((e) => e.ev === name && (!pred || pred(e.d)));
      if (found) return resolve(found.d);
      const timer = setTimeout(() => {
        st.listeners = st.listeners.filter((x) => x !== l);
        reject(new Error(`timeout waiting for ${name}`));
      }, ms || 15000);
      const l = (ev, d) => {
        if (ev === name && (!pred || pred(d))) {
          clearTimeout(timer);
          st.listeners = st.listeners.filter((x) => x !== l);
          resolve(d);
        }
      };
      st.listeners.push(l);
    });
  }

  async function login(base, token, me) {
    await connect(base.replace(/^http/, 'ws') + '/ws');
    await ok('hello', { protocol: 'magnup/1' });
    await ok('auth.resume', { token });
    st.me = me.toLowerCase();
    log('logged in', me);
  }

  // ------------------------------------------------------------------ SDP

  // As the app's withOpusDtx (voice_signal.dart), plus test switches for other Opus params.
  function mungeRemote(sdp) {
    const o = st.opts;
    const nl = sdp.includes('\r\n') ? '\r\n' : '\n';
    let lines = sdp.split(nl);
    const opus = new Set();
    for (const l of lines) {
      const m = /^a=rtpmap:(\d+) opus\/48000/i.exec(l);
      if (m) opus.add(m[1]);
    }
    const extra = o.opusFmtp || {};
    if (o.dtx !== false) extra.usedtx = extra.usedtx ?? '1';
    lines = lines.map((l) => {
      for (const pt of opus) {
        if (l.startsWith(`a=fmtp:${pt} `)) {
          const kv = Object.fromEntries(l.slice(`a=fmtp:${pt} `.length).split(';').map((x) => x.split('=')));
          for (const [k, v] of Object.entries(extra)) if (v === null) delete kv[k]; else kv[k] = v;
          if (o.dtx === false) delete kv.usedtx;
          return `a=fmtp:${pt} ` + Object.entries(kv).map(([k, v]) => `${k}=${v}`).join(';');
        }
      }
      return l;
    });
    // Candidates: the test may point the server's port at an impairment relay, or keep
    // only TCP (ICE-TCP) candidates.
    lines = lines.filter((l) => {
      if (!l.startsWith('a=candidate:')) return true;
      if (o.tcpOnly && / udp /i.test(l)) return false;
      if (o.udpOnly && / tcp /i.test(l)) return false;
      return true;
    });
    if (o.portMap) {
      lines = lines.map((l) => {
        if (!l.startsWith('a=candidate:')) return l;
        const parts = l.split(' ');
        // a=candidate:foundation component proto prio ip port typ ...
        const proto = parts[2].toLowerCase();
        const port = parts[5];
        const to = o.portMap[`${proto}:${port}`];
        if (to) parts[5] = String(to);
        return parts.join(' ');
      });
    }
    return lines.join(nl);
  }

  // ------------------------------------------------------------------ voice

  function signal(step) {
    const p = st.queue.then(step);
    st.queue = p.catch((e) => log('signal step failed', String(e)));
    return p;
  }

  function camLayers() {
    return [
      { rid: 'l', active: true, scaleResolutionDownBy: 4, maxBitrate: 150000 },
      { rid: 'm', active: true, scaleResolutionDownBy: 2, maxBitrate: 450000 },
      { rid: 'h', active: true, scaleResolutionDownBy: 1, maxBitrate: 1200000 },
    ];
  }

  function screenLayers() {
    return [
      { rid: 'l', active: true, scaleResolutionDownBy: 2, maxBitrate: 500000, maxFramerate: 8 },
      { rid: 'h', active: true, scaleResolutionDownBy: 1, maxBitrate: 2000000 },
    ];
  }

  async function openMic() {
    const o = st.opts;
    return navigator.mediaDevices.getUserMedia({
      audio: { echoCancellation: o.aec ?? true, noiseSuppression: o.ns ?? true, autoGainControl: o.agc ?? true },
      video: false,
    });
  }

  async function join(room, opts) {
    st.opts = Object.assign({}, opts || {});
    st.room = room;
    st.joinedAt = performance.now() / 1000;
    const micP = openMic();
    const j = await ok('voice.join', { room, caps: ['queue'] });
    st.iceServers = j.ice_servers || [];
    let ice = st.iceServers;
    if (st.opts.turnUrlFilter) {
      ice = ice.map((s) => ({ ...s, urls: (Array.isArray(s.urls) ? s.urls : [s.urls]).filter((u) => u.includes(st.opts.turnUrlFilter)) })).filter((s) => s.urls.length);
    }
    if (st.opts.turnRewrite) {
      ice = ice.map((s) => ({ ...s, urls: (Array.isArray(s.urls) ? s.urls : [s.urls]).map((u) => u.replace(st.opts.turnRewrite[0], st.opts.turnRewrite[1])) }));
    }
    log('ice servers', ice);
    const pc = new RTCPeerConnection({
      iceServers: ice,
      iceTransportPolicy: st.opts.relayOnly ? 'relay' : 'all',
      bundlePolicy: 'max-bundle',
    });
    st.pc = pc;
    pc.onconnectionstatechange = () => {
      st.states.push({ t: performance.now(), pc: pc.connectionState });
      log('pc', pc.connectionState);
      if (pc.connectionState === 'failed' && st.opts.autoRestart !== false) restartIce();
    };
    pc.oniceconnectionstatechange = () => {
      st.states.push({ t: performance.now(), ice: pc.iceConnectionState });
      log('ice', pc.iceConnectionState);
      if (pc.iceConnectionState === 'disconnected' && st.opts.autoRestart !== false) {
        // As the app: repaired after 3 s if it does not come back by itself.
        clearTimeout(st.iceTimer);
        st.iceTimer = setTimeout(() => {
          if (pc.iceConnectionState === 'disconnected') restartIce();
        }, 3000);
      }
    };
    pc.ontrack = onTrack;
    const mic = pc.addTransceiver('audio', { direction: 'sendonly' });
    const video = (layers) => {
      if (st.opts.simulcast === false) return pc.addTransceiver('video', { direction: 'sendonly' });
      return pc.addTransceiver('video', { direction: 'sendonly', sendEncodings: layers() });
    };
    const cam = video(camLayers);
    const scr = video(screenLayers);
    const scrAudio = pc.addTransceiver('audio', { direction: 'sendonly' });
    st.senders = { mic: mic.sender, cam: cam.sender, screen: scr.sender, screenaudio: scrAudio.sender };
    await signal(() => negotiate(false));
    const m = await micP;
    st.mic = m;
    if (!st.opts.muted) await mic.sender.replaceTrack(m.getAudioTracks()[0]);
    if (st.opts.camera) await cameraOn();
    st.statsTimer = setInterval(collectStats, 1000);
    return j;
  }

  async function negotiate(restart) {
    const pc = st.pc;
    if (restart) pc.restartIce();
    const offer = await pc.createOffer();
    await pc.setLocalDescription(offer);
    const byOrder = ['audio', 'camera', 'screen', 'screenaudio'];
    const labels = {};
    pc.getTransceivers().forEach((t, i) => {
      if (i < byOrder.length && t.mid) labels[t.mid] = byOrder[i];
    });
    const f = await req('voice.offer', { room: st.room, sdp: offer.sdp, tracks: labels });
    if (!f.ok) {
      try {
        await pc.setLocalDescription({ type: 'rollback' });
      } catch (_) {}
      throw new Error('voice.offer refused: ' + JSON.stringify(f.err));
    }
    await pc.setRemoteDescription({ type: 'answer', sdp: mungeRemote(f.r.sdp) });
    log('negotiated', restart ? 'restart' : 'first');
  }

  function restartIce() {
    if (!st.pc || st.restarting) return;
    st.restarting = true;
    st.restarts = (st.restarts || 0) + 1;
    log('ice restart');
    signal(() => negotiate(true)).finally(() => (st.restarting = false));
  }

  function onServerOffer(d) {
    if (!st.room || (d.room || '').toLowerCase() !== st.room.toLowerCase()) return;
    signal(async () => {
      const pc = st.pc;
      if (!pc) return;
      if (d.tracks) Object.assign(st.lines, d.tracks);
      await pc.setRemoteDescription({ type: 'offer', sdp: mungeRemote(d.sdp) });
      const answer = await pc.createAnswer();
      await pc.setLocalDescription(answer);
      await ok('voice.answer', { room: st.room, sdp: answer.sdp });
      log('answered server offer');
      sendLayers();
    });
  }

  function onTrack(e) {
    const mid = e.transceiver && e.transceiver.mid;
    const info = st.lines[mid] || {};
    const user = (info.user || (e.streams[0] && e.streams[0].id) || '?').toLowerCase();
    const kind = info.kind || e.track.kind;
    const key = `${user}|${kind}`;
    log('track', key, mid);
    const el = document.createElement(e.track.kind === 'audio' ? 'audio' : 'video');
    el.autoplay = true;
    el.playsInline = true;
    el.muted = e.track.kind === 'video';
    el.dataset.key = key;
    el.srcObject = new MediaStream([e.track]);
    document.body.appendChild(el);
    el.play().catch((err) => log('play failed', String(err)));
    st.remote[key] = { track: e.track, el, mid, kind: e.track.kind };
    if (e.track.kind === 'video') {
      el.width = 320;
      const first = () => {
        st.firstFrame[key] = performance.now() / 1000;
        log('first frame', key);
      };
      if (el.requestVideoFrameCallback) el.requestVideoFrameCallback(first);
      el.addEventListener('resize', () => log('video size', key, el.videoWidth, el.videoHeight));
    }
    sendLayers();
  }

  // Every remote picture is shown (wanted at `st.opts.layer`, default "h").
  function sendLayers() {
    const caps = {};
    for (const [k, v] of Object.entries(st.lines)) {
      if (v.kind === 'camera' || v.kind === 'screen') caps[`${v.user.toLowerCase()}|${v.kind}`] = (st.opts.layers || {})[v.kind] || st.opts.layer || 'h';
    }
    const code = Object.entries(caps).map(([k, v]) => `${k}=${v}`).sort().join(',');
    if (!code || code === st.sentLayers) return;
    st.sentLayers = code;
    req('voice.layers', { room: st.room, caps });
  }

  async function cameraOn(constraints) {
    let s;
    if (st.opts.rotated) {
      s = rotatedCamera(st.opts.rotated);
    } else {
      s = await navigator.mediaDevices.getUserMedia({
        audio: false,
        video: constraints || { width: { ideal: 1280 }, height: { ideal: 720 }, frameRate: { ideal: 24 } },
      });
    }
    st.cam = s;
    const sender = st.senders.cam;
    await sender.replaceTrack(s.getVideoTracks()[0]);
    // As the app's applyMode for a camera: keep the frame rate (smooth).
    try {
      const p = sender.getParameters();
      p.degradationPreference = 'maintain-framerate';
      await sender.setParameters(p);
    } catch (_) {}
    await ok('voice.media', { room: st.room, camera: true, screen: !!st.screen });
  }

  // A camera whose frames carry a rotation (as a phone held upright: the frames stay
  // landscape and are tagged 90°). Chrome passes VideoFrame.rotation to the encoder,
  // which sends it as the CVO extension, the same as a phone's libwebrtc.
  function rotatedCamera(deg) {
    const canvas = new OffscreenCanvas(640, 480);
    const g = canvas.getContext('2d');
    const gen = new MediaStreamTrackGenerator({ kind: 'video' });
    const w = gen.writable.getWriter();
    let n = 0;
    const t0 = performance.now();
    const tick = async () => {
      g.fillStyle = `hsl(${(n * 5) % 360},70%,50%)`;
      g.fillRect(0, 0, 640, 480);
      g.fillStyle = '#fff';
      g.font = '80px sans-serif';
      g.fillText('UP ' + n, 40, 120);
      g.fillRect(300, 300, 40, 160);
      const ts = Math.round((performance.now() - t0) * 1000);
      let f;
      try {
        f = new VideoFrame(canvas, { timestamp: ts, rotation: deg });
      } catch (e) {
        f = new VideoFrame(canvas, { timestamp: ts });
        st.rotationUnsupported = String(e);
      }
      n++;
      try {
        await w.write(f);
      } catch (_) {}
    };
    st.rotTimer = setInterval(tick, 1000 / 24);
    return new MediaStream([gen]);
  }

  async function cameraOff() {
    await st.senders.cam.replaceTrack(null);
    if (st.cam) st.cam.getTracks().forEach((t) => t.stop());
    clearInterval(st.rotTimer);
    st.cam = null;
    await ok('voice.media', { room: st.room, camera: false, screen: !!st.screen });
  }

  async function screenOn() {
    // Headless tests: a synthetic "screen" (a canvas with moving text) as the shared
    // picture; getDisplayMedia needs a picker.
    const c = document.createElement('canvas');
    c.width = 1920;
    c.height = 1080;
    const g = c.getContext('2d');
    let n = 0;
    st.scrTimer = setInterval(() => {
      g.fillStyle = '#fafafa';
      g.fillRect(0, 0, 1920, 1080);
      g.fillStyle = '#123';
      g.font = '28px monospace';
      for (let i = 0; i < 30; i++) g.fillText(`Satır ${i} — paylaşılan ekran ${n} ${'x'.repeat((n + i) % 40)}`, 40, 40 + i * 34);
      n++;
    }, 100);
    const s = c.captureStream(15);
    st.screen = s;
    const sender = st.senders.screen;
    await sender.replaceTrack(s.getVideoTracks()[0]);
    try {
      const p = sender.getParameters();
      p.degradationPreference = 'maintain-resolution';
      await sender.setParameters(p);
    } catch (_) {}
    await ok('voice.media', { room: st.room, camera: !!st.cam, screen: true });
  }

  // A real tab, as the web app shares it (voice.dart shareWeb, _applyScreenMode).
  async function shareTab(mode) {
    const s = await navigator.mediaDevices.getDisplayMedia({
      video: { width: { max: 1920 }, height: { max: 1080 }, frameRate: { ideal: mode === 'motion' ? 30 : 15, max: 30 } },
      audio: false,
    });
    st.screen = s;
    const t = s.getVideoTracks()[0];
    t.contentHint = mode === 'motion' ? 'motion' : 'detail';
    await st.senders.screen.replaceTrack(t);
    await shareMode(mode);
    await ok('voice.media', { room: st.room, camera: !!st.cam, screen: true });
  }

  async function shareMode(mode) {
    const t = st.screen.getVideoTracks()[0];
    const motion = mode === 'motion';
    t.contentHint = motion ? 'motion' : 'detail';
    const h = t.getSettings().height, limit = motion ? 720 : 1080, fps = motion ? 30 : 15;
    const base = h && h > limit ? h / limit : 1;
    const p = st.senders.screen.getParameters();
    for (const e of p.encodings) {
      const top = e.rid === 'h' || p.encodings.length === 1;
      e.scaleResolutionDownBy = base * (top ? 1 : 2);
      if (top) e.maxBitrate = motion ? 3500000 : 2000000;
      e.maxFramerate = top ? fps : Math.min(15, Math.max(5, Math.ceil(fps / 2)));
    }
    await st.senders.screen.setParameters(p);
  }

  // mode "replace": the track comes off the sender (as the app in 4.2.0); "enabled": the
  // track stays and sends silence (DTX), as the app since 4.2.1.
  async function setMuted(m, mode) {
    mode = mode || st.opts.muteMode || 'replace';
    if (mode.startsWith('enabled')) {
      st.mic.getAudioTracks()[0].enabled = !m;
    } else if (mode === 'soft') {
      // As the app since 4.2.1: silence first (the listener's decoder ends the sound
      // cleanly), the server told and the track taken off a little later.
      if (m) {
        st.mic.getAudioTracks()[0].enabled = false;
        await new Promise((r) => setTimeout(r, 120));
      } else {
        st.mic.getAudioTracks()[0].enabled = true;
        await st.senders.mic.replaceTrack(st.mic.getAudioTracks()[0]);
      }
    } else {
      await st.senders.mic.replaceTrack(m ? null : st.mic.getAudioTracks()[0]);
    }
    if (mode !== 'enabled-nosignal') await ok('voice.mute', { room: st.room, muted: m });
    if (mode === 'soft' && m) await st.senders.mic.replaceTrack(null);
  }

  async function leave() {
    clearInterval(st.statsTimer);
    if (st.room) await req('voice.leave', { room: st.room });
    if (st.pc) st.pc.close();
    st.pc = null;
    st.room = null;
    // Joining again starts afresh: no picture or line of the last stay.
    for (const r of Object.values(st.remote)) r.el.remove();
    st.remote = {};
    st.lines = {};
    st.sentLayers = '';
  }

  // ------------------------------------------------------------------ stats

  async function collectStats() {
    const pc = st.pc;
    if (!pc) return;
    const rep = await pc.getStats();
    const row = { t: performance.now() / 1000, pc: pc.connectionState, ice: pc.iceConnectionState, in: {}, out: {}, pair: null };
    const tracks = {};
    for (const [k, v] of Object.entries(st.remote)) tracks[v.track.id] = k;
    const byId = new Map();
    rep.forEach((s) => byId.set(s.id, s));
    rep.forEach((s) => {
      if (s.type === 'inbound-rtp') {
        const key = tracks[s.trackIdentifier] || `${s.kind}:${s.mid}`;
        const r = {
          kind: s.kind,
          packetsReceived: s.packetsReceived,
          packetsLost: s.packetsLost,
          jitter: s.jitter,
          bytesReceived: s.bytesReceived,
          nackCount: s.nackCount,
          jitterBufferDelay: s.jitterBufferDelay,
          jitterBufferEmittedCount: s.jitterBufferEmittedCount,
          jitterBufferTargetDelay: s.jitterBufferTargetDelay,
        };
        if (s.kind === 'audio') {
          Object.assign(r, {
            totalSamplesReceived: s.totalSamplesReceived,
            concealedSamples: s.concealedSamples,
            silentConcealedSamples: s.silentConcealedSamples,
            concealmentEvents: s.concealmentEvents,
            insertedSamplesForDeceleration: s.insertedSamplesForDeceleration,
            removedSamplesForAcceleration: s.removedSamplesForAcceleration,
            audioLevel: s.audioLevel,
            totalAudioEnergy: s.totalAudioEnergy,
            fecPacketsReceived: s.fecPacketsReceived,
            packetsDiscarded: s.packetsDiscarded,
          });
        } else {
          Object.assign(r, {
            framesDecoded: s.framesDecoded,
            framesDropped: s.framesDropped,
            framesReceived: s.framesReceived,
            keyFramesDecoded: s.keyFramesDecoded,
            freezeCount: s.freezeCount,
            totalFreezesDuration: s.totalFreezesDuration,
            pauseCount: s.pauseCount,
            totalPausesDuration: s.totalPausesDuration,
            frameWidth: s.frameWidth,
            frameHeight: s.frameHeight,
            framesPerSecond: s.framesPerSecond,
            pliCount: s.pliCount,
            firCount: s.firCount,
          });
        }
        row.in[key] = r;
      } else if (s.type === 'outbound-rtp') {
        const key = `${s.kind}:${s.mid}:${s.rid || ''}`;
        row.out[key] = {
          kind: s.kind,
          packetsSent: s.packetsSent,
          bytesSent: s.bytesSent,
          retransmittedPacketsSent: s.retransmittedPacketsSent,
          nackCount: s.nackCount,
          pliCount: s.pliCount,
          frameWidth: s.frameWidth,
          frameHeight: s.frameHeight,
          framesPerSecond: s.framesPerSecond,
          qualityLimitationReason: s.qualityLimitationReason,
          targetBitrate: s.targetBitrate,
          active: s.active,
        };
      } else if (s.type === 'remote-inbound-rtp') {
        const key = `rin:${s.kind}:${s.localId || s.id}`;
        row.out[key] = { kind: s.kind, roundTripTime: s.roundTripTime, fractionLost: s.fractionLost, packetsLost: s.packetsLost, jitter: s.jitter };
      } else if (s.type === 'candidate-pair' && s.nominated && s.state === 'succeeded') {
        const lc = byId.get(s.localCandidateId) || {};
        const rc = byId.get(s.remoteCandidateId) || {};
        row.pair = {
          rtt: s.currentRoundTripTime,
          availableOutgoingBitrate: s.availableOutgoingBitrate,
          local: `${lc.candidateType}/${lc.protocol}${lc.relayProtocol ? '/' + lc.relayProtocol : ''}`,
          remote: `${rc.candidateType}/${rc.protocol}:${rc.port}`,
          bytesSent: s.bytesSent,
          bytesReceived: s.bytesReceived,
          consentRequestsSent: s.consentRequestsSent,
        };
      }
    });
    for (const [k, v] of Object.entries(st.remote)) {
      if (v.kind === 'video' && row.in[k]) {
        row.in[k].videoWidth = v.el.videoWidth;
        row.in[k].videoHeight = v.el.videoHeight;
      }
    }
    st.statsLog.push(row);
  }

  return {
    st,
    login,
    ok,
    req,
    join,
    leave,
    cameraOn,
    cameraOff,
    screenOn,
    shareTab,
    shareMode,
    sender: (k) => st.senders[k],
    pc: () => st.pc,
    el: (k) => st.remote[k].el,
    layers: (caps) => ok('voice.layers', { room: st.room, caps }),
    setMuted,
    restartIce,
    waitEvent,
    log,
    stats: () => st.statsLog,
    takeStats: () => {
      const s = st.statsLog;
      st.statsLog = [];
      return s;
    },
    logs: () => st.log,
    firstFrames: () => Object.fromEntries(Object.entries(st.firstFrame).map(([k, v]) => [k, Math.round((v - st.joinedAt) * 100) / 100])),
    summary: () => ({ room: st.room, pc: st.pc && st.pc.connectionState, remote: Object.keys(st.remote), restarts: st.restarts || 0, rotationUnsupported: st.rotationUnsupported }),
  };
})();
window.E2E = E2E;
