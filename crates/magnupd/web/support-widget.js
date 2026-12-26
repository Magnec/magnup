// Magnup site widget (5.0, karar 0062, docs/OMNICHANNEL.md §6.1).
// <script src="https://YOUR-MAGNUP-SERVER/support/widget.js" data-key="WIDGET-KEY" async></script>
//
// Safety: text is only ever written with textContent (never parsed as HTML); no eval, no
// cookies, nothing loaded from anywhere else; everything lives in a closed Shadow DOM, so
// the page's styles and scripts do not reach into it and it does not reach into the page.
(function () {
  'use strict';
  var script = document.currentScript;
  if (!script || window.__magnupWidget) return;
  window.__magnupWidget = true;
  var key = script.getAttribute('data-key') || '';
  if (!/^[A-Za-z0-9_-]{24}$/.test(key)) return;
  var base = new URL(script.src);
  var wsUrl = (base.protocol === 'https:' ? 'wss://' : 'ws://') + base.host + '/support/widget/ws?key=' + encodeURIComponent(key);
  var store = 'magnup-widget:' + key;
  var tr = /^tr\b/i.test(navigator.language || '');
  var T = tr
    ? { placeholder: 'Mesajınızı yazın…', send: 'Gönder', open: 'Sohbeti aç', close: 'Kapat', by: 'Magnup ile', offline: 'Bağlantı yok, yeniden deneniyor…', too_fast: 'Biraz yavaş: birkaç saniye sonra tekrar deneyin.', too_long: 'Mesaj çok uzun.', busy: 'Şu an çok yoğun, birazdan tekrar deneyin.', error: 'Mesaj gönderilemedi.', closed: 'Bu sohbet şu an mesaj almıyor.', rate: 'Puan', rated: 'Teşekkürler! Puanınız: ', low: 'Kötü', high: 'Çok iyi', comment: 'Eklemek istediğiniz bir şey var mı? (isteğe bağlı)', sendComment: 'Yorumu gönder', thanks: 'Teşekkürler!',
        call: 'Sesli görüşme iste', video: 'Görüntülü görüşme iste', calling: ' sizi arıyor', accept: 'Yanıtla', acceptVideo: 'Kamerayla yanıtla', decline: 'Reddet', waiting: 'Temsilci bekleniyor…', cancel: 'Vazgeç', connecting: 'Bağlanıyor…', mute: 'Mikrofonu kapat', unmute: 'Mikrofonu aç', camOn: 'Kamerayı aç', camOff: 'Kamerayı kapat', hang: 'Görüşmeyi bitir', nobody: 'Şu an görüşebilecek kimse yok. Mesajınızı yazın, dönüş yapalım.', noMic: 'Mikrofona ulaşılamadı. Tarayıcının iznini denetleyin.', noCam: 'Kameraya ulaşılamadı.', ended: 'Görüşme bitti.', missed: 'Cevapsız arama.', failed: 'Bağlantı kurulamadı.', writeFirst: 'Önce bir mesaj yazın, sonra görüşme isteyin.' }
    : { placeholder: 'Write a message…', send: 'Send', open: 'Open chat', close: 'Close', by: 'by Magnup', offline: 'Offline, reconnecting…', too_fast: 'A little slower: try again in a few seconds.', too_long: 'The message is too long.', busy: 'Very busy right now, try again soon.', error: 'The message could not be sent.', closed: 'This chat is not taking messages right now.', rate: 'Rating', rated: 'Thank you! Your rating: ', low: 'Poor', high: 'Excellent', comment: 'Anything you would like to add? (optional)', sendComment: 'Send comment', thanks: 'Thank you!',
        call: 'Ask for a voice call', video: 'Ask for a video call', calling: ' is calling you', accept: 'Answer', acceptVideo: 'Answer with camera', decline: 'Decline', waiting: 'Waiting for an agent…', cancel: 'Cancel', connecting: 'Connecting…', mute: 'Mute', unmute: 'Unmute', camOn: 'Turn camera on', camOff: 'Turn camera off', hang: 'End call', nobody: 'Nobody can take a call right now. Write to us and we will get back to you.', noMic: 'The microphone could not be reached. Check your browser’s permission.', noCam: 'The camera could not be reached.', ended: 'The call has ended.', missed: 'Missed call.', failed: 'Could not connect.', writeFirst: 'Write a message first, then ask for a call.' };

  function get() { try { return localStorage.getItem(store); } catch (e) { return null; } }
  function set(v) { try { localStorage.setItem(store, v); } catch (e) {} }
  function el(tag, cls, text) { var e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; }

  var host = el('div');
  host.style.cssText = 'position:fixed;bottom:20px;z-index:2147483000;';
  var root = host.attachShadow({ mode: 'closed' });
  var css = el('style');
  css.textContent =
    ':host{all:initial}*{box-sizing:border-box;font-family:system-ui,-apple-system,"Segoe UI",Roboto,sans-serif}' +
    '.btn{width:56px;height:56px;border-radius:50%;border:0;cursor:pointer;color:#fff;box-shadow:0 6px 20px rgba(0,0,0,.25);display:flex;align-items:center;justify-content:center}' +
    '.btn svg{width:26px;height:26px;fill:#fff}' +
    '.panel{display:none;flex-direction:column;width:min(360px,calc(100vw - 24px));height:min(520px,calc(100vh - 110px));background:#fff;color:#1b1b1f;border-radius:14px;box-shadow:0 10px 40px rgba(0,0,0,.28);overflow:hidden;margin-bottom:12px}' +
    '.panel.open{display:flex}.head{color:#fff;padding:14px 16px;display:flex;align-items:center;gap:8px}.head b{flex:1;font-size:15px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}' +
    '.x{background:none;border:0;color:#fff;font-size:22px;line-height:1;cursor:pointer;padding:0 4px}' +
    '.list{flex:1;overflow-y:auto;padding:12px;background:#f6f6f8;display:flex;flex-direction:column;gap:6px}' +
    '.m{max-width:82%;padding:8px 11px;border-radius:12px;font-size:14px;line-height:1.4;white-space:pre-wrap;word-wrap:break-word;overflow-wrap:anywhere}' +
    '.me{align-self:flex-end;color:#fff}.agent{align-self:flex-start;background:#fff;border:1px solid #e3e3e8}.who{font-size:11px;color:#6b6b76;margin:0 0 2px 2px}' +
    '.note{align-self:center;font-size:12px;color:#6b6b76;text-align:center}' +
    '.form{display:flex;gap:6px;padding:10px;border-top:1px solid #e3e3e8;background:#fff}' +
    '.form textarea{flex:1;resize:none;border:1px solid #d6d6de;border-radius:10px;padding:8px 10px;font-size:14px;max-height:110px;color:#1b1b1f;background:#fff}' +
    '.form button{border:0;border-radius:10px;color:#fff;padding:0 14px;font-size:14px;cursor:pointer}' +
    '.sv{align-self:flex-start;background:#fff;border:1px solid #e3e3e8;border-radius:12px;padding:10px;max-width:92%;display:flex;flex-direction:column;gap:8px}' +
    '.sv .row{display:flex;gap:6px}.sv .row button{width:40px;height:40px;border-radius:10px;border:1px solid #d6d6de;background:#fff;color:#1b1b1f;font-size:16px;font-weight:600;cursor:pointer}' +
    '.sv .row button[aria-pressed=true]{color:#fff;border-color:transparent}.sv .ends{display:flex;justify-content:space-between;font-size:11px;color:#6b6b76}' +
    '.sv textarea{resize:none;border:1px solid #d6d6de;border-radius:10px;padding:8px;font-size:13px;color:#1b1b1f;background:#fff}.sv .go{align-self:flex-end;border:0;border-radius:10px;color:#fff;padding:7px 12px;font-size:13px;cursor:pointer}.sv .done{font-size:13px;color:#3d3d45}' +
    '.ic{background:rgba(255,255,255,.16);border:0;border-radius:8px;width:32px;height:32px;cursor:pointer;display:none;align-items:center;justify-content:center;padding:0}.ic svg{width:17px;height:17px;fill:#fff}.ic:hover{background:rgba(255,255,255,.28)}' +
    '.call{display:none;flex-direction:column;align-items:center;gap:10px;padding:14px;background:#17171c;color:#fff;font-size:14px;text-align:center}.call.on{display:flex}' +
    '.call .pic{position:relative;width:100%;display:none}.call .pic.on{display:block}.call video{width:100%;max-height:230px;border-radius:10px;background:#000;object-fit:contain;display:block}' +
    '.call .self{position:absolute;right:8px;bottom:8px;width:84px;border-radius:8px;border:1px solid rgba(255,255,255,.35);display:none;transform:scaleX(-1)}' +
    '.call .row{display:flex;gap:8px;flex-wrap:wrap;justify-content:center}.call button{border:0;border-radius:10px;padding:9px 14px;font-size:14px;font-weight:600;cursor:pointer;color:#fff;background:#3a3a44}.call button svg{width:20px;height:20px;fill:#fff;display:block}' +
    '.call .yes{background:#1f9d57}.call .no{background:#d63b3b}.call .off{background:#fff}.call .off svg{fill:#17171c}' +
    '.by{font-size:11px;text-align:center;padding:4px 0 8px;background:#fff}.by a{color:#6b6b76;text-decoration:none}';
  root.appendChild(css);
  var wrap = el('div');
  // The button stays at the page's edge when the wider panel opens above it.
  wrap.style.cssText = 'display:flex;flex-direction:column;align-items:flex-end';
  var panel = el('div', 'panel');
  var head = el('div', 'head');
  var title = el('b', null, '');
  var x = el('button', 'x', '×');
  x.setAttribute('aria-label', T.close);
  var svgNS = 'http://www.w3.org/2000/svg';
  function icon(d) {
    var s = document.createElementNS(svgNS, 'svg');
    s.setAttribute('viewBox', '0 0 24 24');
    s.setAttribute('aria-hidden', 'true');
    var p = document.createElementNS(svgNS, 'path');
    p.setAttribute('d', d);
    s.appendChild(p);
    return s;
  }
  var PHONE = 'M6.6 10.8a15.1 15.1 0 0 0 6.6 6.6l2.2-2.2a1 1 0 0 1 1-.24c1.1.37 2.3.57 3.6.57a1 1 0 0 1 1 1V20a1 1 0 0 1-1 1A17 17 0 0 1 3 4a1 1 0 0 1 1-1h3.5a1 1 0 0 1 1 1c0 1.25.2 2.45.57 3.57a1 1 0 0 1-.25 1z';
  var CAM = 'M17 10.5V7a1 1 0 0 0-1-1H4a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-3.5l4 4v-11z';
  var MIC = 'M12 14a3 3 0 0 0 3-3V5a3 3 0 0 0-6 0v6a3 3 0 0 0 3 3zm5-3a5 5 0 0 1-10 0H5a7 7 0 0 0 6 6.9V21h2v-3.1A7 7 0 0 0 19 11z';
  function iconButton(cls, d, label) {
    var b = el('button', cls);
    b.type = 'button';
    b.setAttribute('aria-label', label);
    b.title = label;
    b.appendChild(icon(d));
    return b;
  }
  var askVoice = iconButton('ic', PHONE, T.call);
  var askVideo = iconButton('ic', CAM, T.video);
  var callBox = el('div', 'call');
  callBox.setAttribute('role', 'region');
  head.appendChild(title);
  head.appendChild(askVoice);
  head.appendChild(askVideo);
  head.appendChild(x);
  var list = el('div', 'list');
  list.setAttribute('role', 'log');
  list.setAttribute('aria-live', 'polite');
  var form = el('form', 'form');
  var input = el('textarea');
  input.rows = 1;
  input.maxLength = 2000;
  input.placeholder = T.placeholder;
  input.setAttribute('aria-label', T.placeholder);
  var send = el('button', null, T.send);
  send.type = 'submit';
  form.appendChild(input);
  form.appendChild(send);
  var by = el('div', 'by');
  var link = el('a', null, T.by);
  link.href = 'https://magnup.com';
  link.target = '_blank';
  link.rel = 'noopener noreferrer';
  by.appendChild(link);
  panel.appendChild(head);
  panel.appendChild(callBox);
  panel.appendChild(list);
  panel.appendChild(form);
  panel.appendChild(by);
  var btn = el('button', 'btn');
  btn.setAttribute('aria-label', T.open);
  var svg = document.createElementNS(svgNS, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  var path = document.createElementNS(svgNS, 'path');
  path.setAttribute('d', 'M4 3h16a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H8l-4 4V5a2 2 0 0 1 2-2z');
  svg.appendChild(path);
  btn.appendChild(svg);
  wrap.appendChild(panel);
  wrap.appendChild(btn);
  root.appendChild(wrap);

  var color = '#5B5BD6';
  var greeting = '';
  var shown = {};
  var ws = null;
  var ready = false;
  var retry = 1000;
  var pending = {};
  var nextId = 1;

  function paint() {
    btn.style.background = color;
    head.style.background = color;
    send.style.background = color;
    var mine = root.querySelectorAll('.me');
    for (var i = 0; i < mine.length; i++) mine[i].style.background = color;
  }
  function note(text) {
    var n = el('div', 'note', text);
    list.appendChild(n);
    list.scrollTop = list.scrollHeight;
    setTimeout(function () { if (n.parentNode) n.parentNode.removeChild(n); }, 6000);
  }
  function add(m) {
    if (m.id != null && shown[m.id]) return;
    if (m.id != null) shown[m.id] = true;
    if (m.from === 'agent' && m.name) list.appendChild(el('div', 'who', m.name));
    var b = el('div', 'm ' + (m.from === 'me' ? 'me' : 'agent'), m.text);
    if (m.from === 'me') b.style.background = color;
    list.appendChild(b);
    if (m.survey && typeof m.survey === 'object') list.appendChild(survey(m.survey.rating));
    list.scrollTop = list.scrollHeight;
  }
  // A satisfaction survey: 1–5, then an optional comment. Answers go over the socket.
  function survey(rating) {
    var box = el('div', 'sv');
    box.setAttribute('role', 'group');
    box.setAttribute('aria-label', T.rate);
    function done(r) {
      while (box.firstChild) box.removeChild(box.firstChild);
      box.appendChild(el('div', 'done', T.rated + r + '/5'));
    }
    if (rating >= 1 && rating <= 5) { done(rating); return box; }
    var row = el('div', 'row');
    var chosen = 0;
    var buttons = [];
    var extra = el('div');
    extra.style.cssText = 'display:none;flex-direction:column;gap:8px';
    var cm = el('textarea');
    cm.rows = 2;
    cm.maxLength = 1000;
    cm.placeholder = T.comment;
    cm.setAttribute('aria-label', T.comment);
    var go = el('button', 'go', T.sendComment);
    go.type = 'button';
    go.style.background = color;
    extra.appendChild(cm);
    extra.appendChild(go);
    for (var n = 1; n <= 5; n++) {
      (function (n) {
        var b = el('button', null, String(n));
        b.type = 'button';
        b.setAttribute('aria-pressed', 'false');
        b.onclick = function () {
          if (!ready) { note(T.offline); return; }
          chosen = n;
          ws.send(JSON.stringify({ t: 'survey', rating: n }));
          for (var i = 0; i < buttons.length; i++) {
            var on = i + 1 === n;
            buttons[i].setAttribute('aria-pressed', on ? 'true' : 'false');
            buttons[i].style.background = on ? color : '#fff';
          }
          extra.style.display = 'flex';
        };
        buttons.push(b);
        row.appendChild(b);
      })(n);
    }
    go.onclick = function () {
      if (!ready || !chosen) return;
      ws.send(JSON.stringify({ t: 'survey', rating: chosen, comment: cm.value.trim() }));
      done(chosen);
    };
    var ends = el('div', 'ends');
    ends.appendChild(el('span', null, '1 · ' + T.low));
    ends.appendChild(el('span', null, '5 · ' + T.high));
    box.appendChild(row);
    box.appendChild(ends);
    box.appendChild(extra);
    return box;
  }

  // ---- Calls (K3e): only when the site's owner has them on. Nothing is opened before the
  // visitor presses a button; sound and picture go to the Magnup server, not to the agent's
  // own address.
  var canCall = !!(window.RTCPeerConnection && navigator.mediaDevices && navigator.mediaDevices.getUserMedia);
  var wrote = false;
  var call = null; // { id, video, name, state, pc, mic, cam, muted, agent, since }
  var chime = null;
  function tell(f) { if (ws && ws.readyState === 1) ws.send(JSON.stringify(f)); }
  function openPanel() { panel.classList.add('open'); btn.style.outline = ''; }
  function button(cls, text, f) { var b = el('button', cls, text); b.type = 'button'; b.onclick = f; return b; }

  // The microphone (and camera), asked for with the visitor's own press.
  function media(video) {
    return navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true }, video: video ? { width: { ideal: 640 }, height: { ideal: 480 } } : false })
      .catch(function (e) {
        if (!video) throw e;
        note(T.noCam);
        return media(false);
      });
  }
  function stopCall(text) {
    var c = call;
    call = null;
    if (chime) { clearInterval(chime); chime = null; }
    if (c) {
      clearInterval(c.clock);
      if (c.pc) { c.pc.onconnectionstatechange = c.pc.ontrack = null; c.pc.close(); }
      [c.mic, c.cam].forEach(function (t) { if (t) t.stop(); });
      if (c.sound) c.sound.srcObject = null;
    }
    draw();
    if (text) note(text);
  }
  function ask(video) {
    if (call) return;
    if (!ready) { note(T.offline); return; }
    if (!wrote) { note(T.writeFirst); input.focus(); return; }
    call = { state: 'waiting', video: video };
    draw();
    media(video).then(function (s) {
      if (!call || call.state !== 'waiting') { s.getTracks().forEach(function (t) { t.stop(); }); return; }
      take(s);
      tell({ t: 'call.ask', video: video });
    }, function () { stopCall(T.noMic); });
  }
  function take(s) { call.mic = s.getAudioTracks()[0] || null; call.cam = s.getVideoTracks()[0] || null; }
  function accept(video) {
    if (!call || call.state !== 'ringing') return;
    call.state = 'taking';
    if (chime) { clearInterval(chime); chime = null; btn.style.outline = ''; }
    draw();
    media(video).then(function (s) {
      if (!call || call.state !== 'taking') { s.getTracks().forEach(function (t) { t.stop(); }); return; }
      take(s);
      tell({ t: 'call.accept', id: call.id });
    }, function () {
      if (call) tell({ t: 'call.decline', id: call.id });
      stopCall(T.noMic);
    });
  }
  function hang() {
    if (!call) return;
    if (call.state === 'waiting') tell({ t: 'call.unask' });
    else tell({ t: call.state === 'ringing' ? 'call.decline' : 'call.end', id: call.id });
    stopCall(call.state === 'on' ? T.ended : null);
  }
  function state() { if (call && call.id) tell({ t: 'rtc.media', id: call.id, muted: !!call.muted, camera: !!call.cam }); }
  function mute() {
    call.muted = !call.muted;
    if (call.mic) call.mic.enabled = !call.muted;
    state();
    draw();
  }
  function camera() {
    var c = call;
    if (!c || !c.camLine) return;
    if (c.cam) {
      c.cam.stop();
      c.cam = null;
      c.camLine.sender.replaceTrack(null);
      state();
      draw();
      return;
    }
    navigator.mediaDevices.getUserMedia({ video: { width: { ideal: 640 }, height: { ideal: 480 } } }).then(function (s) {
      var t = s.getVideoTracks()[0];
      if (call !== c) { t.stop(); return; }
      c.cam = t;
      c.camLine.sender.replaceTrack(t);
      state();
      draw();
    }, function () { note(T.noCam); });
  }
  function offer(restart) {
    var c = call, pc = c.pc;
    return pc.createOffer(restart ? { iceRestart: true } : undefined).then(function (o) { return pc.setLocalDescription(o); }).then(function () {
      if (call !== c) return;
      var lines = {};
      if (c.micLine.mid) lines[c.micLine.mid] = 'audio';
      if (c.camLine.mid) lines[c.camLine.mid] = 'camera';
      tell({ t: 'rtc.offer', id: c.id, sdp: pc.localDescription.sdp, tracks: lines });
    });
  }
  function start(servers) {
    var c = call;
    var pc = c.pc = new RTCPeerConnection({ iceServers: servers || [], bundlePolicy: 'max-bundle' });
    // Both lines from the start: the camera is turned on and off without a new agreement.
    c.micLine = pc.addTransceiver(c.mic || 'audio', { direction: 'sendonly' });
    c.camLine = pc.addTransceiver(c.cam || 'video', { direction: 'sendonly' });
    c.lines = {};
    c.pictures = {};
    pc.ontrack = function (e) {
      if (e.track.kind === 'audio') {
        if (!c.sound) { c.sound = new Audio(); c.sound.autoplay = true; c.sound.srcObject = new MediaStream(); }
        c.sound.srcObject.addTrack(e.track);
        var p = c.sound.play();
        if (p && p.catch) p.catch(function () {});
      } else {
        c.pictures[(c.lines[e.transceiver.mid] || {}).kind || 'camera'] = e.track;
        draw();
      }
    };
    var tries = 0;
    pc.onconnectionstatechange = function () {
      if (call !== c) return;
      if (pc.connectionState === 'connected') {
        tries = 0;
        if (c.state !== 'on') {
          c.state = 'on';
          c.since = Date.now();
          c.clock = setInterval(draw, 1000);
          state();
        }
        draw();
      } else if (pc.connectionState === 'failed') {
        // Another way through the network, twice at most.
        if (tries++ < 2) offer(true); else { tell({ t: 'call.end', id: c.id }); stopCall(T.failed); }
      }
    };
    offer(false).catch(function () { tell({ t: 'call.end', id: c.id }); stopCall(T.failed); });
  }
  function onCall(f) {
    if (f.t === 'call') {
      if (f.state === 'ringing') {
        if (call) return;
        call = { id: f.id, video: f.video === true, name: String(f.name || ''), state: 'ringing' };
        openPanel();
        // The button too, for whoever closed the panel.
        chime = setInterval(function () { btn.style.outline = btn.style.outline ? '' : '3px solid #fff'; }, 600);
        draw();
      } else if (f.state === 'active') {
        // Answered, or what was asked for.
        if (!call || !call.mic) { tell({ t: 'call.end', id: f.id }); return; }
        call.id = f.id;
        if (f.name) call.name = String(f.name);
        call.state = 'joining';
        tell({ t: 'rtc.join', id: f.id });
        draw();
      } else if (f.state === 'nobody') {
        if (call && call.state === 'waiting') stopCall(T.nobody);
      } else if ((f.state === 'ended' || f.state === 'failed') && call && (f.id == null || f.id === call.id)) {
        stopCall(f.state === 'failed' ? T.failed : f.reason === 'missed' || (f.reason === 'cancelled') ? T.missed : f.reason === 'elsewhere' ? null : T.ended);
      }
      return;
    }
    if (!call) return;
    if (f.t === 'call.agent') {
      call.agent = f;
      draw();
    } else if (f.t === 'rtc.join') {
      if (!call.pc) start(f.ice_servers);
    } else if (f.t === 'rtc.answer') {
      call.pc.setRemoteDescription({ type: 'answer', sdp: f.sdp }).catch(function () {});
    } else if (f.t === 'rtc.offer') {
      var c = call, pc = c.pc;
      c.lines = f.tracks || {};
      pc.setRemoteDescription({ type: 'offer', sdp: f.sdp }).then(function () { return pc.createAnswer(); }).then(function (a) { return pc.setLocalDescription(a); }).then(function () {
        if (call === c) tell({ t: 'rtc.answer', id: c.id, sdp: pc.localDescription.sdp });
      }).catch(function () {});
    }
  }
  function clock(ms) { var s = Math.floor(ms / 1000); return Math.floor(s / 60) + ':' + ('0' + (s % 60)).slice(-2); }
  var parts = null;
  var drawn = false;
  // The call's place at the top of the panel, as things stand now. The pictures stay the
  // same elements, so they do not flicker.
  function draw() {
    callBox.classList.toggle('on', !!call);
    askVoice.disabled = askVideo.disabled = !!call;
    askVoice.style.opacity = askVideo.style.opacity = call ? '.4' : '';
    if (!!call !== drawn) { drawn = !!call; list.scrollTop = list.scrollHeight; }
    if (!call) {
      while (callBox.firstChild) callBox.removeChild(callBox.firstChild);
      parts = null;
      return;
    }
    if (!parts) {
      var pic = el('div', 'pic');
      var them = el('video');
      var self = el('video', 'self');
      [them, self].forEach(function (v) { v.autoplay = true; v.muted = true; v.playsInline = true; pic.appendChild(v); });
      var line = el('div');
      line.setAttribute('role', 'status');
      var row = el('div', 'row');
      callBox.appendChild(pic);
      callBox.appendChild(line);
      callBox.appendChild(row);
      parts = { pic: pic, them: them, self: self, line: line, row: row, state: '' };
    }
    var a = call.agent || {};
    var on = call.state === 'on';
    var track = call.pictures ? (a.screen && call.pictures.screen) || (a.camera && call.pictures.camera) || null : null;
    show(parts.them, track);
    show(parts.self, on || call.state === 'joining' ? call.cam : null);
    parts.self.style.display = call.cam ? 'block' : 'none';
    parts.them.style.display = track ? 'block' : 'none';
    parts.pic.classList.toggle('on', !!(track || (call.cam && parts.self.srcObject)));
    parts.pic.style.minHeight = !track && call.cam ? '84px' : '';
    var text = call.state === 'ringing' ? (call.name || title.textContent) + T.calling : call.state === 'waiting' ? T.waiting : on ? (call.name ? call.name + ' · ' : '') + clock(Date.now() - call.since) : T.connecting;
    if (parts.line.textContent !== text) parts.line.textContent = text;
    var key = [call.state, !!call.muted, !!call.cam].join();
    if (key === parts.state) return;
    parts.state = key;
    var row = parts.row;
    while (row.firstChild) row.removeChild(row.firstChild);
    if (call.state === 'ringing') {
      row.appendChild(button('yes', T.accept, function () { accept(false); }));
      if (call.video) row.appendChild(button('yes', T.acceptVideo, function () { accept(true); }));
      row.appendChild(button('no', T.decline, hang));
    } else if (on) {
      var m = iconButton(call.muted ? 'off' : '', MIC, call.muted ? T.unmute : T.mute);
      m.setAttribute('aria-pressed', call.muted ? 'true' : 'false');
      m.onclick = mute;
      var v = iconButton(call.cam ? 'off' : '', CAM, call.cam ? T.camOff : T.camOn);
      v.setAttribute('aria-pressed', call.cam ? 'true' : 'false');
      v.onclick = camera;
      row.appendChild(m);
      row.appendChild(v);
      row.appendChild(button('no', T.hang, hang));
    } else {
      row.appendChild(button('no', T.cancel, hang));
    }
  }
  function show(v, track) {
    var now = v.srcObject && v.srcObject.getVideoTracks()[0];
    if ((now || null) === (track || null)) return;
    v.srcObject = track ? new MediaStream([track]) : null;
  }
  askVoice.onclick = function () { ask(false); };
  askVideo.onclick = function () { ask(true); };
  window.addEventListener('pagehide', function () { if (call && call.id) tell({ t: 'call.end', id: call.id }); });

  function connect() {
    try { ws = new WebSocket(wsUrl); } catch (e) { return; }
    ws.onopen = function () {
      retry = 1000;
      ws.send(JSON.stringify({ t: 'hello', visitor: get() || undefined, calls: canCall }));
    };
    ws.onmessage = function (ev) {
      var f;
      try { f = JSON.parse(ev.data); } catch (e) { return; }
      if (f.t === 'welcome') {
        ready = true;
        if (f.visitor) set(f.visitor);
        var c = f.config || {};
        if (typeof c.color === 'string' && /^#[0-9a-fA-F]{6}$/.test(c.color)) color = c.color;
        title.textContent = c.title || '';
        greeting = c.greeting || '';
        host.style.right = c.position === 'left' ? '' : '20px';
        host.style.left = c.position === 'left' ? '20px' : '';
        wrap.style.alignItems = c.position === 'left' ? 'flex-start' : 'flex-end';
        by.style.display = c.branding === false ? 'none' : '';
        askVoice.style.display = askVideo.style.display = c.calls === true && canCall ? 'flex' : 'none';
        while (list.firstChild) list.removeChild(list.firstChild);
        shown = {};
        if (greeting) add({ from: 'agent', name: '', text: greeting });
        (f.messages || []).forEach(add);
        wrote = (f.messages || []).length > 0;
        paint();
        // The socket broke during a call: the sound goes on, and so does the call.
        if (call && call.id && call.pc) tell({ t: 'call.back', id: call.id });
      } else if (f.t === 'ack') {
        delete pending[f.id];
        if (f.message) { add(f.message); wrote = true; }
      } else if (f.t === 'call' || f.t === 'call.agent' || /^rtc\./.test(f.t)) {
        onCall(f);
      } else if (f.t === 'msg' && f.message) {
        add(f.message);
        if (!panel.classList.contains('open') && f.message.from === 'agent') btn.style.outline = '3px solid #fff';
      } else if (f.t === 'error') {
        note(T[f.code] || T.error);
      }
    };
    ws.onclose = function () {
      ready = false;
      setTimeout(connect, retry);
      retry = Math.min(retry * 2, 30000);
    };
  }
  btn.onclick = function () {
    panel.classList.toggle('open');
    btn.style.outline = '';
    if (panel.classList.contains('open')) input.focus();
  };
  x.onclick = function () { panel.classList.remove('open'); };
  form.onsubmit = function (e) {
    e.preventDefault();
    var text = input.value.trim();
    if (!text) return;
    if (!ready) { note(T.offline); return; }
    var id = nextId++;
    pending[id] = text;
    ws.send(JSON.stringify({ t: 'msg', id: id, text: text }));
    input.value = '';
  };
  input.onkeydown = function (e) {
    if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); form.requestSubmit ? form.requestSubmit() : form.onsubmit(e); }
  };
  host.style.right = '20px';
  paint();
  (document.body || document.documentElement).appendChild(host);
  connect();
})();
