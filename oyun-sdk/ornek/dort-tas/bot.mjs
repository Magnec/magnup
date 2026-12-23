// Dört Taş — Magnup için örnek oyun botu (docs/OYUN-API.md).
//
// Bot, oyunun hakemidir: kuralları bilir, hamleleri denetler, her hamleden sonra masanın
// durumunu Magnup'a gönderir. Ekranı index.html çizer.
//
// Çalıştırma (Node 22 ya da üstü; başka paket gerekmez):
//   MAGNUP_WS=wss://chat.magnup.com/ws \
//   MAGNUP_TOKEN=<bot jetonu> \
//   OYUN_UI=https://oyunum.example/dort-tas/ \
//   node bot.mjs
//
// Bot hesabını ve jetonunu sunucu yöneticisi yönetim panelinden (Botlar) oluşturur.

const WS = process.env.MAGNUP_WS || "wss://chat.magnup.com/ws";
const TOKEN = process.env.MAGNUP_TOKEN;
const UI = process.env.OYUN_UI;
if (!TOKEN || !UI) {
  console.error("MAGNUP_TOKEN ve OYUN_UI gerekli");
  process.exit(1);
}

const ROWS = 6;
const COLS = 7;

/** Masalar: id → {board, turn, last, seats} */
const games = new Map();

// ---- Oyunun kuralları ------------------------------------------------------------

function newGame(seats) {
  return { board: Array.from({ length: ROWS }, () => Array(COLS).fill(null)), turn: 0, last: null, win: null, seats };
}

/** `col` sütununa `seat`'in taşını bırakır; olmazsa hata metni döner. */
function drop(g, seat, col) {
  if (g.turn !== seat) return "Sıra sende değil";
  if (!Number.isInteger(col) || col < 0 || col >= COLS) return "Geçersiz sütun";
  for (let r = ROWS - 1; r >= 0; r--) {
    if (g.board[r][col] === null) {
      g.board[r][col] = seat;
      g.last = [r, col];
      g.turn = 1 - seat;
      return null;
    }
  }
  return "Bu sütun dolu";
}

/** Dört taşı yan yana getiren var mı? Varsa o dört hücre. */
function winner(g) {
  const dirs = [[0, 1], [1, 0], [1, 1], [1, -1]];
  for (let r = 0; r < ROWS; r++)
    for (let c = 0; c < COLS; c++) {
      const s = g.board[r][c];
      if (s === null) continue;
      for (const [dr, dc] of dirs) {
        const cells = [[r, c]];
        for (let k = 1; k < 4; k++) {
          const rr = r + dr * k, cc = c + dc * k;
          if (rr < 0 || rr >= ROWS || cc < 0 || cc >= COLS || g.board[rr][cc] !== s) break;
          cells.push([rr, cc]);
        }
        if (cells.length === 4) return { seat: s, cells };
      }
    }
  return null;
}

const full = (g) => g.board[0].every((x) => x !== null);

// ---- Magnup bağlantısı -----------------------------------------------------------

let socket;
let nextId = 1;
const pending = new Map();

function call(m, p = {}) {
  return new Promise((resolve, reject) => {
    const id = nextId++;
    pending.set(id, { resolve, reject });
    socket.send(JSON.stringify({ id, m, p }));
  });
}

/** Masanın durumunu Magnup'a gönderir: her koltuğun ve izleyicinin göreceği. */
function sendState(id, g, outcome) {
  const view = { board: g.board, turn: g.turn, last: g.last, win: g.win?.cells ?? null, rows: ROWS, cols: COLS };
  // Bu oyunda gizli bilgi yok; herkes aynı şeyi görür. Okey gibi bir oyunda her koltuğa
  // yalnız kendi taşlarını koyardınız.
  return call("game.state", { id, views: [view, view], spectator: view, turn: outcome ? undefined : g.turn, outcome });
}

async function onStarted({ id, seats }) {
  const g = newGame(seats);
  games.set(id, g);
  await sendState(id, g);
  console.log(`masa ${id} başladı: ${seats.join(" - ")}`);
}

async function onMove({ id, seat, move, user }) {
  const g = games.get(id);
  if (!g) return call("game.reject", { id, seat, msg: "Bot bu masayı bilmiyor (yeniden başlatılmış olabilir)" });
  if (move?.resign) {
    games.delete(id); // Magnup çekilmeyi kendisi sonuçlandırır.
    return;
  }
  const err = drop(g, seat, move?.col);
  if (err) return call("game.reject", { id, seat, msg: err });
  const w = winner(g);
  if (w) {
    g.win = w;
    games.delete(id);
    return sendState(id, g, { winners: [w.seat], draw: false, scores: [], reason: `${user} dört taşı birleştirdi` });
  }
  if (full(g)) {
    games.delete(id);
    return sendState(id, g, { winners: [], draw: true, scores: [], reason: "Tahta doldu" });
  }
  return sendState(id, g);
}

function connect() {
  socket = new WebSocket(WS);
  socket.onopen = async () => {
    try {
      await call("hello", { protocol: "magnup/1", client: { name: "dort-tas-bot", version: "1.0" } });
      await call("auth.resume", { token: TOKEN });
      const r = await call("game.register", {
        key: "dort-tas",
        name: "Dört Taş",
        min: 2,
        max: 2,
        ui: UI,
        about: "Dört taşı yan yana, alt alta ya da çapraz getiren kazanır.",
      });
      console.log(`bağlandı; oyun anahtarı ${r.key}`);
    } catch (e) {
      console.error("bağlanamadı:", e.message);
      socket.close();
    }
  };
  socket.onmessage = (ev) => {
    const f = JSON.parse(ev.data);
    if (f.re !== undefined) {
      const w = pending.get(f.re);
      pending.delete(f.re);
      if (!w) return;
      f.ok ? w.resolve(f.r) : w.reject(Object.assign(new Error(f.err?.msg), { code: f.err?.code }));
      return;
    }
    const handlers = {
      "game.started": onStarted,
      "game.move": onMove,
      // Masa kapanınca (bitti, herkes kalktı) belleği boşaltın.
      "game.table": ({ table }) => table?.status === "done" && games.delete(table.id),
    };
    handlers[f.ev]?.(f.d)?.catch?.((e) => console.error(f.ev, e.message));
  };
  socket.onclose = () => {
    for (const w of pending.values()) w.reject(new Error("bağlantı kapandı"));
    pending.clear();
    console.log("bağlantı koptu; 5 sn sonra yeniden");
    setTimeout(connect, 5000);
  };
}

connect();
