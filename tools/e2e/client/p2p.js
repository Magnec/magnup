// Reference measurement without the SFU: two peer connections in one page, browser to
// browser, with the impairment relay between them. Used to see what Chrome itself does
// with a codec setting (Opus alone, Opus + RED, DTX) on the same lossy path, so the SFU's
// numbers can be compared with a "best case".
'use strict';

const P2P = (() => {
  const st = { a: null, b: null, statsLog: [] };

  function onlyCodecs(pc, kind, wanted) {
    for (const t of pc.getTransceivers()) {
      const caps = RTCRtpReceiver.getCapabilities(kind).codecs;
      const pick = [];
      for (const w of wanted) for (const c of caps) if (c.mimeType.toLowerCase() === w) pick.push(c);
      try {
        t.setCodecPreferences(pick);
      } catch (e) {}
    }
  }

  function candPort(sdp) {
    const all = [...sdp.matchAll(/a=candidate:\S+ 1 udp \d+ (\S+) (\d+) typ host/gi)];
    const m = all.find((x) => x[1] === '127.0.0.1') || all[0];
    return m ? { ip: m[1], port: +m[2] } : null;
  }

  // Phase 1: create both ends and gather; returns B's address for the relay.
  async function setup(opts) {
    st.opts = opts || {};
    const a = new RTCPeerConnection();
    const b = new RTCPeerConnection();
    st.a = a;
    st.b = b;
    const mic = await navigator.mediaDevices.getUserMedia({ audio: true });
    a.addTransceiver(mic.getAudioTracks()[0], { direction: 'sendonly' });
    const codecs = st.opts.red ? ['audio/red', 'audio/opus'] : ['audio/opus'];
    onlyCodecs(a, 'audio', codecs);
    b.ontrack = (e) => {
      const el = document.createElement('audio');
      el.autoplay = true;
      el.srcObject = new MediaStream([e.track]);
      document.body.appendChild(el);
      st.track = e.track;
    };
    const offer = await a.createOffer();
    await a.setLocalDescription(offer);
    await waitGather(a);
    // B learns A only from A's checks through the relay.
    const offerSdp = a.localDescription.sdp.split('\r\n').filter((l) => !l.startsWith('a=candidate')).join('\r\n');
    await b.setRemoteDescription({ type: 'offer', sdp: offerSdp });
    const ans = await b.createAnswer();
    await b.setLocalDescription(ans);
    await waitGather(b);
    return candPort(b.localDescription.sdp);
  }

  // Phase 2: A is told B lives at the relay's port.
  async function connect(relayPort) {
    let sdp = st.b.localDescription.sdp;
    let done = false;
    sdp = sdp
      .split('\r\n')
      .map((l) => {
        if (!l.startsWith('a=candidate')) return l;
        if (done) return null;
        done = true;
        return `a=candidate:1 1 udp 2122260223 127.0.0.1 ${relayPort} typ host`;
      })
      .filter((l) => l !== null)
      .join('\r\n');
    await st.a.setRemoteDescription({ type: 'answer', sdp });
    st.timer = setInterval(collect, 1000);
  }

  function waitGather(pc) {
    return new Promise((r) => {
      if (pc.iceGatheringState === 'complete') return r();
      pc.onicegatheringstatechange = () => pc.iceGatheringState === 'complete' && r();
      setTimeout(r, 3000);
    });
  }

  async function collect() {
    const rep = await st.b.getStats();
    const row = { t: performance.now() / 1000, pc: st.b.connectionState, in: {}, out: {}, pair: null };
    rep.forEach((s) => {
      if (s.type === 'inbound-rtp' && s.kind === 'audio') row.in['peer|audio'] = s;
    });
    st.statsLog.push(JSON.parse(JSON.stringify(row)));
  }

  return {
    setup,
    connect,
    takeStats: () => {
      const s = st.statsLog;
      st.statsLog = [];
      return s;
    },
    state: () => st.b && st.b.connectionState,
  };
})();
window.P2P = P2P;
