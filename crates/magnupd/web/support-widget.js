// Magnup site widget (5.0, karar 0062, docs/OMNICHANNEL.md §6.1).
// <script src="https://YOUR-MAGNUP-SERVER/support/widget.js" data-key="WIDGET-KEY" async></script>
//
// A signed-in customer (docs/DESTEK-API.md §3): before the script, the page's server writes
//   window.magnupIdentity = { id, email, name, exp, hash };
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
    ? { whoTitle: 'Size dönebilmemiz için', whoClosed: 'Şu an mesai dışındayız. Mesajınızı bırakın, size dönelim.', name: 'Adınız', email: 'E-posta adresiniz', start: 'Devam', skip: 'Atla', badEmail: 'E-posta adresini denetleyin.', help: 'Yardım konuları', helpFind: 'Yardım konularında ara…', helpNone: 'Bu konuda bir yazı yok. Bize yazabilirsiniz.', back: 'Geri', usual: 'Genelde {t} yanıtlıyoruz', mins: '{n} dakika içinde', hours: '{n} saat içinde', file: 'Dosya ekle', sending: 'Gönderiliyor…', seen: 'Görüldü', typing: 'yazıyor…', file_kind: 'Bu tür dosyalar gönderilemez.', too_big: 'Dosya çok büyük (en fazla 10 MB).', remove: 'Kaldır', download: 'İndir', placeholder: 'Mesajınızı yazın…', send: 'Gönder', open: 'Sohbeti aç', close: 'Kapat', by: 'Magnup ile', offline: 'Bağlantı yok, yeniden deneniyor…', too_fast: 'Biraz yavaş: birkaç saniye sonra tekrar deneyin.', too_long: 'Mesaj çok uzun.', busy: 'Şu an çok yoğun, birazdan tekrar deneyin.', error: 'Mesaj gönderilemedi.', closed: 'Bu sohbet şu an mesaj almıyor.', rate: 'Puan', rated: 'Teşekkürler! Puanınız: ', low: 'Kötü', high: 'Çok iyi', comment: 'Eklemek istediğiniz bir şey var mı? (isteğe bağlı)', sendComment: 'Yorumu gönder', thanks: 'Teşekkürler!',
        call: 'Sesli görüşme iste', video: 'Görüntülü görüşme iste', calling: ' sizi arıyor', accept: 'Yanıtla', acceptVideo: 'Kamerayla yanıtla', decline: 'Reddet', waiting: 'Temsilci bekleniyor…', cancel: 'Vazgeç', connecting: 'Bağlanıyor…', mute: 'Mikrofonu kapat', unmute: 'Mikrofonu aç', camOn: 'Kamerayı aç', camOff: 'Kamerayı kapat', hang: 'Görüşmeyi bitir', nobody: 'Şu an görüşebilecek kimse yok. Mesajınızı yazın, dönüş yapalım.', noMic: 'Mikrofona ulaşılamadı. Tarayıcının iznini denetleyin.', noCam: 'Kameraya ulaşılamadı.', ended: 'Görüşme bitti.', missed: 'Cevapsız arama.', failed: 'Bağlantı kurulamadı.', writeFirst: 'Önce bir mesaj yazın, sonra görüşme isteyin.' }
    : { whoTitle: 'So that we can get back to you', whoClosed: 'We are closed right now. Leave a message and we will get back to you.', name: 'Your name', email: 'Your e-mail address', start: 'Continue', skip: 'Skip', badEmail: 'Check the e-mail address.', help: 'Help topics', helpFind: 'Search help topics…', helpNone: 'Nothing written about this. You can write to us.', back: 'Back', usual: 'We usually reply {t}', mins: 'within {n} min', hours: 'within {n} h', file: 'Attach a file', sending: 'Sending…', seen: 'Seen', typing: 'is typing…', file_kind: 'Files of this kind cannot be sent.', too_big: 'The file is too big (10 MB at most).', remove: 'Remove', download: 'Download', placeholder: 'Write a message…', send: 'Send', open: 'Open chat', close: 'Close', by: 'by Magnup', offline: 'Offline, reconnecting…', too_fast: 'A little slower: try again in a few seconds.', too_long: 'The message is too long.', busy: 'Very busy right now, try again soon.', error: 'The message could not be sent.', closed: 'This chat is not taking messages right now.', rate: 'Rating', rated: 'Thank you! Your rating: ', low: 'Poor', high: 'Excellent', comment: 'Anything you would like to add? (optional)', sendComment: 'Send comment', thanks: 'Thank you!',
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
    '.clip{background:none!important;color:#6b6b76!important;padding:0 4px!important;display:flex;align-items:center}.clip svg{width:22px;height:22px;fill:currentColor}.clip:hover{color:#1b1b1f!important}' +
    '.files{display:none;flex-wrap:wrap;gap:6px;padding:8px 10px;background:#fff;border-top:1px solid #e3e3e8}.files.on{display:flex}.files span{display:flex;align-items:center;gap:6px;max-width:100%;background:#f0f0f4;color:#1b1b1f;border-radius:8px;padding:5px 8px;font-size:12px;overflow:hidden}.files b{font-weight:500;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.files button{border:0;background:none;cursor:pointer;font-size:16px;line-height:1;color:#6b6b76;padding:0 2px}.files .bad{color:#b3261e}' +
    '.m img{display:block;max-width:100%;max-height:220px;border-radius:8px;cursor:pointer}.m a{color:inherit;text-decoration:underline;overflow-wrap:anywhere}.m .f{display:block;margin-top:4px}.m .f:first-child{margin-top:0}' +
    '.mark{align-self:flex-end;font-size:11px;color:#6b6b76;margin:-2px 2px 0 0}.dots{font-size:12px;color:#6b6b76;padding:0 14px 8px;background:#f6f6f8;display:none}.dots.on{display:block}' +
    '.head .t{flex:1;min-width:0;display:flex;flex-direction:column}.head .t b{flex:none}.head .t span{font-size:12px;opacity:.9;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.head .t span:empty{display:none}.logo{width:32px;height:32px;border-radius:8px;object-fit:cover;background:#fff;display:none}' +
    '.card{background:#fff;border:1px solid #e3e3e8;border-radius:12px;padding:12px;display:flex;flex-direction:column;gap:8px;font-size:14px;line-height:1.4}.card b{font-size:14px}.card input{border:1px solid #d6d6de;border-radius:10px;padding:9px 10px;font-size:14px;color:#1b1b1f;background:#fff;width:100%}.card .row{display:flex;justify-content:flex-end;gap:6px}' +
    '.card .go{border:0;border-radius:10px;color:#fff;padding:9px 14px;font-size:14px;font-weight:600;cursor:pointer}.card .quiet{border:0;background:none;color:#5b5b66;padding:9px 10px;font-size:14px;cursor:pointer}.card .bad{color:#b3261e;font-size:12px}' +
    '.card .topic{display:block;width:100%;text-align:left;border:0;border-top:1px solid #ececf0;background:none;color:#1b1b1f;padding:10px 2px;font-size:14px;cursor:pointer;overflow-wrap:anywhere}.card .topic:hover{text-decoration:underline}.card .text{white-space:pre-wrap;overflow-wrap:anywhere;color:#3d3d45}' +
    'button:focus-visible,a:focus-visible,input:focus-visible,textarea:focus-visible{outline:2px solid #1b1b1f;outline-offset:2px}input:focus-visible,textarea:focus-visible{outline-width:1.5px;outline-offset:-1px}.head button:focus-visible{outline-color:#fff}' +
    '.card .topic-title{display:block;margin:4px 0}.card .quiet:first-child{padding-left:0}.form.off{display:none}' +
    '.panel.drop{outline:3px dashed rgba(91,91,214,.6);outline-offset:-6px}' +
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
  var CLIP = 'M16.5 6v11.5a4 4 0 0 1-8 0V5a2.5 2.5 0 0 1 5 0v10.5a1 1 0 0 1-2 0V6H10v9.5a2.5 2.5 0 0 0 5 0V5a4 4 0 0 0-8 0v12.5a5.5 5.5 0 0 0 11 0V6z';
  var HELP = 'M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20zm1 17h-2v-2h2v2zm2.1-7.7-.9.9A3.4 3.4 0 0 0 13 15h-2v-.5c0-1.1.4-2.1 1.2-2.8l1.2-1.3A2 2 0 1 0 10 9H8a4 4 0 1 1 7.1 2.3z';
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
  var logo = el('img', 'logo');
  logo.alt = '';
  // A site that does not allow such pictures simply has none.
  logo.onerror = function () { logo.style.display = 'none'; };
  var names = el('div', 't');
  var soon = el('span');
  names.appendChild(title);
  names.appendChild(soon);
  var topics = iconButton('ic', HELP, T.help);
  head.appendChild(logo);
  head.appendChild(names);
  head.appendChild(topics);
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
  var clip = iconButton('clip', CLIP, T.file);
  var pick = el('input');
  pick.type = 'file';
  pick.multiple = true;
  pick.style.display = 'none';
  form.appendChild(pick);
  form.appendChild(clip);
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
  var dots = el('div', 'dots');
  dots.setAttribute('role', 'status');
  panel.appendChild(dots);
  var tray = el('div', 'files');
  panel.appendChild(tray);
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
  var ticket = '';      // for uploads, while this connection lasts
  var held = [];        // files that wait to be sent: { file, id, state }
  var mark = null;      // "Seen", under the last message an agent has read
  var mineLast = 0;
  var agentLast = 0;    // the agent's newest message, and up to which we said it was read
  var toldRead = 0;
  var readTo = 0;

  // ---- Before the first message: who they are (where the business asks), and help topics.
  var asks = 'off';     // off | optional | required
  var open = true;
  var card = null;       // the form's card
  var help = null;      // the topics' card
  var helpTimer = null;
  var skipped = false;
  function button(cls, text, f) { var b = el('button', cls, text); b.type = 'button'; b.onclick = f; return b; }
  function gone(n) { if (n && n.parentNode) n.parentNode.removeChild(n); }
  function askWho() {
    if (asks === 'off' || (asks === 'optional' && (wrote || skipped))) { gone(card); card = null; asks = 'off'; gate(); return; }
    // The same card again after a lost connection: what was typed stays.
    if (card) { list.appendChild(card); gate(); return; }
    card = el('div', 'card');
    card.setAttribute('role', 'group');
    card.setAttribute('aria-label', T.whoTitle);
    card.appendChild(el('b', null, open ? T.whoTitle : T.whoClosed));
    function box(label, type, max, auto) {
      var i = el('input');
      i.type = type;
      i.maxLength = max;
      i.placeholder = label;
      i.autocomplete = auto;
      i.setAttribute('aria-label', label);
      card.appendChild(i);
      return i;
    }
    var n = box(T.name, 'text', 80, 'name');
    var e = box(T.email, 'email', 254, 'email');
    var bad = el('div', 'bad');
    bad.setAttribute('role', 'alert');
    card.appendChild(bad);
    var row = el('div', 'row');
    function over() { skipped = true; asks = 'off'; gone(card); card = null; gate(); input.focus(); }
    if (asks === 'optional') row.appendChild(button('quiet', T.skip, over));
    var go = button('go', T.start, function () {
      var mail = e.value.trim();
      if ((!mail && asks === 'required') || (mail && !/^[^\s@]+@[^\s@]+\.[^\s@.]+$/.test(mail))) { bad.textContent = T.badEmail; e.focus(); return; }
      if (!ready) { note(T.offline); return; }
      if (mail || n.value.trim()) tell({ t: 'who', name: n.value.trim(), email: mail });
      over();
    });
    go.style.background = color;
    n.onkeydown = e.onkeydown = function (ev) { if (ev.key === 'Enter') { ev.preventDefault(); go.click(); } };
    row.appendChild(go);
    card.appendChild(row);
    list.appendChild(card);
    gate();
  }
  // Nothing can be written before a required form is filled in.
  function gate() { form.classList.toggle('off', asks === 'required'); }
  function showHelp() {
    if (help) { gone(help); help = null; return; }
    help = el('div', 'card');
    var find = el('input');
    find.type = 'search';
    find.maxLength = 100;
    find.placeholder = T.helpFind;
    find.setAttribute('aria-label', T.helpFind);
    var found = el('div');
    help.appendChild(el('b', null, T.help));
    help.appendChild(find);
    help.appendChild(found);
    help.found = found;
    help.find = find;
    find.oninput = function () { clearTimeout(helpTimer); helpTimer = setTimeout(function () { tell({ t: 'articles', q: find.value.trim() }); }, 300); };
    list.insertBefore(help, list.firstChild);
    list.scrollTop = 0;
    tell({ t: 'articles', q: '' });
  }
  function onArticles(f) {
    if (!help || f.q !== help.find.value.trim()) return;
    var items = Array.isArray(f.items) ? f.items : [];
    function all() {
      while (help.found.firstChild) help.found.removeChild(help.found.firstChild);
      if (!items.length) help.found.appendChild(el('div', 'text', T.helpNone));
      items.forEach(function (a) {
        help.found.appendChild(button('topic', String(a.title || ''), function () {
          while (help.found.firstChild) help.found.removeChild(help.found.firstChild);
          help.found.appendChild(button('quiet', '‹ ' + T.back, all));
          help.found.appendChild(el('b', 'topic-title', String(a.title || '')));
          help.found.appendChild(el('div', 'text', String(a.text || '')));
          list.scrollTop = 0;
        }));
      });
    }
    all();
  }
  topics.onclick = showHelp;
  function usually(m) {
    if (!(m > 0)) return '';
    // Rounded up to what a person would say.
    var t = m <= 55 ? T.mins.replace('{n}', m <= 5 ? 5 : Math.ceil(m / 10) * 10 > 50 ? 60 : Math.ceil(m / 10) * 10) : T.hours.replace('{n}', Math.ceil(m / 60));
    return T.usual.replace('{t}', t);
  }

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
    var b = el('div', 'm ' + (m.from === 'me' ? 'me' : 'agent'), m.text || null);
    (Array.isArray(m.files) ? m.files : []).forEach(function (f) { var n = shownFile(f); if (n) b.appendChild(n); });
    if (m.from === 'me') { b.style.background = color; if (m.id) mineLast = Math.max(mineLast, m.id); }
    else if (m.id) { agentLast = Math.max(agentLast, m.id); dots.classList.remove('on'); }
    list.appendChild(b);
    seen(readTo);
    tellRead();
    if (m.survey && typeof m.survey === 'object') list.appendChild(survey(m.survey.rating));
    list.scrollTop = list.scrollHeight;
  }
  // A photo in place, anything else as a link. Only addresses of the chat's own server.
  function shownFile(f) {
    if (!f || typeof f.url !== 'string' || f.url.indexOf('/support/files/') !== 0) return null;
    var url = base.origin + f.url;
    var a = el('a', 'f');
    a.href = url;
    a.target = '_blank';
    a.rel = 'noopener noreferrer';
    if (/^image\/(png|jpeg|gif|webp)$/.test(f.mime)) {
      var img = el('img');
      img.alt = String(f.name || '');
      img.loading = 'lazy';
      if (f.width > 0 && f.height > 0) { img.width = Math.min(f.width, 280); img.style.aspectRatio = f.width + '/' + f.height; img.style.height = 'auto'; }
      img.onload = function () { list.scrollTop = list.scrollHeight; };
      img.src = url;
      a.appendChild(img);
    } else {
      a.textContent = '📎 ' + String(f.name || '') + size(f.size);
      a.title = T.download;
    }
    return a;
  }
  function size(n) {
    if (!(n > 0)) return '';
    return n < 1048576 ? ' (' + Math.max(1, Math.round(n / 1024)) + ' KB)' : ' (' + (n / 1048576).toFixed(1) + ' MB)';
  }
  // Under the visitor's last message once an agent has read it.
  function seen(id) {
    readTo = Math.max(readTo, id || 0);
    if (!mineLast || readTo < mineLast || mineLast < agentLast) { if (mark && mark.parentNode) mark.parentNode.removeChild(mark); return; }
    if (!mark) mark = el('div', 'mark', T.seen);
    list.appendChild(mark);
    list.scrollTop = list.scrollHeight;
  }
  // The agent sees that their answer was read: only with the panel open and the page in view.
  function tellRead() {
    if (!ready || agentLast <= toldRead || !panel.classList.contains('open') || document.hidden) return;
    toldRead = agentLast;
    tell({ t: 'read', id: agentLast });
  }
  document.addEventListener('visibilitychange', tellRead);

  function drawTray() {
    while (tray.firstChild) tray.removeChild(tray.firstChild);
    tray.classList.toggle('on', held.length > 0);
    held.forEach(function (h) {
      var s = el('span');
      s.appendChild(el('b', h.state === 'bad' ? 'bad' : null, h.file.name + (h.state === 'up' ? ' · ' + T.sending : '')));
      var x = el('button', null, '×');
      x.type = 'button';
      x.setAttribute('aria-label', T.remove + ': ' + h.file.name);
      x.onclick = function () { if (h.xhr) h.xhr.abort(); held = held.filter(function (o) { return o !== h; }); drawTray(); };
      s.appendChild(x);
      tray.appendChild(s);
    });
  }
  function take_(files) {
    Array.prototype.slice.call(files || []).forEach(function (f) {
      if (held.length >= 10) return;
      if (f.size > 10 * 1048576) { note(T.too_big); return; }
      if (!ready || !ticket) { note(T.offline); return; }
      var h = { file: f, id: null, state: 'up' };
      held.push(h);
      var q = h.xhr = new XMLHttpRequest();
      q.open('POST', base.origin + '/support/widget/files?key=' + encodeURIComponent(key));
      q.setRequestHeader('X-Visitor', ticket);
      q.setRequestHeader('X-Filename', encodeURIComponent(f.name || 'dosya'));
      q.setRequestHeader('Content-Type', f.type || 'application/octet-stream');
      q.onloadend = function () {
        h.xhr = null;
        if (held.indexOf(h) < 0) return;
        var a = {};
        try { a = JSON.parse(q.responseText); } catch (e) {}
        if (q.status === 200 && typeof a.file === 'string') { h.id = a.file; h.state = 'ok'; }
        else { held = held.filter(function (o) { return o !== h; }); note(T[a.error] || T.error); }
        drawTray();
        if (h.then) { h.then = null; if (held.every(function (o) { return o.state === 'ok'; })) submit(); }
      };
      q.send(f);
    });
    drawTray();
  }
  clip.onclick = function () { pick.click(); };
  pick.onchange = function () { take_(pick.files); pick.value = ''; };
  input.addEventListener('paste', function (e) {
    var f = e.clipboardData && e.clipboardData.files;
    if (f && f.length) { e.preventDefault(); take_(f); }
  });
  panel.addEventListener('dragover', function (e) { if (e.dataTransfer && Array.prototype.indexOf.call(e.dataTransfer.types, 'Files') >= 0) { e.preventDefault(); panel.classList.add('drop'); } });
  panel.addEventListener('dragleave', function (e) { if (e.target === panel) panel.classList.remove('drop'); });
  panel.addEventListener('drop', function (e) { panel.classList.remove('drop'); if (e.dataTransfer && e.dataTransfer.files.length) { e.preventDefault(); take_(e.dataTransfer.files); } });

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
  function openPanel() { panel.classList.add('open'); btn.style.outline = ''; tellRead(); }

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

  // Who the page says is signed in (signed by its server; checked by ours).
  function who() {
    var i = window.magnupIdentity;
    return i && typeof i === 'object' ? { id: i.id, email: i.email, name: i.name, exp: i.exp, hash: i.hash } : undefined;
  }
  var quiet = null;
  function connect() {
    try { ws = new WebSocket(wsUrl); } catch (e) { return; }
    ws.onopen = function () {
      retry = 1000;
      ws.send(JSON.stringify({ t: 'hello', visitor: get() || undefined, calls: canCall, identity: who() }));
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
        ticket = f.upload || '';
        // Uploads of a connection that broke: the ones that are there are kept for the message.
        mineLast = agentLast = 0;
        readTo = f.read || 0;
        toldRead = 0;
        if (greeting) add({ from: 'agent', name: '', text: greeting });
        (f.messages || []).forEach(add);
        wrote = (f.messages || []).length > 0;
        open = c.open !== false;
        asks = c.form === 'required' || c.form === 'optional' ? c.form : 'off';
        soon.textContent = usually(c.reply_minutes);
        logo.style.display = 'none';
        if (/^data:image\/(png|jpeg|webp);base64,[A-Za-z0-9+/=]+$/.test(c.logo || '')) { logo.src = c.logo; logo.style.display = 'block'; }
        topics.style.display = c.articles === true ? 'flex' : 'none';
        if (help) list.insertBefore(help, list.firstChild);
        askWho();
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
      } else if (f.t === 'typing') {
        dots.textContent = T.typing;
        dots.classList.add('on');
        clearTimeout(quiet);
        quiet = setTimeout(function () { dots.classList.remove('on'); }, 5000);
      } else if (f.t === 'articles') {
        onArticles(f);
      } else if (f.t === 'read') {
        seen(f.id);
      } else if (f.t === 'error' && f.code === 'identity') {
        // For the site's developer; the visitor goes on without being known.
        if (window.console) console.warn('Magnup: magnupIdentity was refused (signature, secret or exp).');
      } else if (f.t === 'error' && (f.code === 'who' || f.code === 'email')) {
        // The page was changed while it was open: the form is asked for now.
        asks = 'required';
        skipped = false;
        askWho();
        back();
        if (f.code === 'email') note(T.badEmail);
      } else if (f.t === 'error') {
        back();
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
    if (panel.classList.contains('open')) { (card && asks === 'required' ? card.querySelector('input') : input).focus(); list.scrollTop = list.scrollHeight; tellRead(); }
  };
  x.onclick = function () { panel.classList.remove('open'); };
  // What could not be sent goes back into the box: nobody writes a message twice.
  function back() {
    for (var id in pending) { if (!input.value) input.value = pending[id]; delete pending[id]; }
  }
  function submit() {
    var text = input.value.trim();
    if (!text && !held.length) return;
    if (!ready) { note(T.offline); return; }
    // Still going up: sent by itself once the last one is there.
    var up = held.filter(function (h) { return h.state === 'up'; });
    if (up.length) { up.forEach(function (h) { h.then = true; }); return; }
    var id = nextId++;
    pending[id] = text;
    ws.send(JSON.stringify({ t: 'msg', id: id, text: text, files: held.map(function (h) { return h.id; }) }));
    input.value = '';
    held = [];
    drawTray();
  }
  form.onsubmit = function (e) { e.preventDefault(); submit(); };
  var typedAt = 0;
  input.addEventListener('input', function () {
    if (!ready || !wrote || !input.value || Date.now() - typedAt < 2500) return;
    typedAt = Date.now();
    tell({ t: 'typing' });
  });
  input.onkeydown = function (e) {
    if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); form.requestSubmit ? form.requestSubmit() : form.onsubmit(e); }
  };
  host.style.right = '20px';
  paint();
  (document.body || document.documentElement).appendChild(host);
  connect();
})();
