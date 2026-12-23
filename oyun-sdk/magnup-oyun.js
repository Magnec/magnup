/*!
 * Magnup Oyun SDK 1.0 — bir Magnup oyununun web sayfası için (docs/OYUN-API.md).
 * SPDX-License-Identifier: MIT (oyun-sdk/LICENSE). Oyununuz istediğiniz lisansla yayımlanabilir.
 *
 * Magnup oyun sayfanızı şu adresle açar:
 *   https://oyununuz.example/#ticket=...&server=https://chat.magnup.com&ws=wss://chat.magnup.com/ws/game&id=42
 * Bu dosya o bilgileri okur, Magnup sunucusuna bağlanır ve masayı size verir.
 *
 *   const oyun = await MagnupOyun.baglan();
 *   oyun.on("masa", (masa) => ciz(masa));        // her değişiklikte
 *   oyun.on("red", (neden) => uyar(neden));      // botunuz hamleyi reddetti
 *   await oyun.hamle({ sutun: 3 });              // hamle önerin; hakem botunuzdur
 *
 * İngilizce adlar da çalışır: MagnupGame.connect(), game.on("table"|"rejected"), game.move().
 * Bağımlılığı yoktur; modern tarayıcılarda çalışır. Lisans: MIT.
 */
(function (root) {
  "use strict";

  var PROTOCOL = "magnup/1";

  function readHash() {
    var out = {};
    var h = (root.location && root.location.hash ? root.location.hash : "").replace(/^#/, "");
    h.split("&").forEach(function (kv) {
      if (!kv) return;
      var i = kv.indexOf("=");
      var k = decodeURIComponent(i < 0 ? kv : kv.slice(0, i));
      out[k] = i < 0 ? "" : decodeURIComponent(kv.slice(i + 1));
    });
    return out;
  }

  function wsAddress(server) {
    return server.replace(/\/+$/, "").replace(/^https:/, "wss:").replace(/^http:/, "ws:") + "/ws/game";
  }

  function Game(opts) {
    this.ticket = opts.ticket;
    this.ws = opts.ws || wsAddress(opts.server);
    this.server = opts.server || "";
    this.tableId = Number(opts.id) || null;
    this.table = null; // son masa: {id, kind, status, seats, you, turn, game, outcome, ...}
    this.user = null; // {id, username, display_name, avatar, ...}
    this._handlers = {};
    this._pending = {};
    this._next = 1;
    this._socket = null;
    this._closed = false;
    this._retry = 0;
    this._ping = null;
  }

  var ALIAS = { table: "masa", rejected: "red", status: "durum", error: "hata" };

  Game.prototype.on = function (name, fn) {
    name = ALIAS[name] || name;
    (this._handlers[name] = this._handlers[name] || []).push(fn);
    if (name === "masa" && this.table) fn(this.table);
    return this;
  };

  Game.prototype.off = function (name, fn) {
    name = ALIAS[name] || name;
    this._handlers[name] = (this._handlers[name] || []).filter(function (f) {
      return f !== fn;
    });
    return this;
  };

  Game.prototype._emit = function (name, value) {
    (this._handlers[name] || []).forEach(function (fn) {
      try {
        fn(value);
      } catch (e) {
        if (root.console) console.error(e);
      }
    });
  };

  Game.prototype._send = function (m, p) {
    var self = this;
    return new Promise(function (resolve, reject) {
      if (!self._socket || self._socket.readyState !== 1) return reject(new Error("Bağlantı yok"));
      var id = self._next++;
      self._pending[id] = { resolve: resolve, reject: reject };
      self._socket.send(JSON.stringify({ id: id, m: m, p: p || {} }));
    });
  };

  Game.prototype._open = function () {
    var self = this;
    return new Promise(function (resolve, reject) {
      var s;
      try {
        s = new WebSocket(self.ws);
      } catch (e) {
        return reject(e);
      }
      self._socket = s;
      self._emit("durum", "baglaniyor");
      s.onopen = function () {
        self._send("hello", { protocol: PROTOCOL, client: { name: "magnup-oyun-sdk", version: "1.0" } })
          .then(function () {
            return self._send("auth.game", { ticket: self.ticket });
          })
          .then(function (r) {
            self.user = r.user || null;
            self._retry = 0;
            self._setTable(r.table);
            self._emit("durum", "bagli");
            clearInterval(self._ping);
            self._ping = setInterval(function () {
              self._send("ping").catch(function () {});
            }, 25000);
            resolve(self);
          })
          .catch(function (e) {
            self._closed = /expired|süresi|unauthorized/i.test(String(e && e.code)) || self._closed;
            reject(e);
            s.close();
          });
      };
      s.onmessage = function (ev) {
        var f;
        try {
          f = JSON.parse(ev.data);
        } catch (e) {
          return;
        }
        if (f.re !== undefined) {
          var w = self._pending[f.re];
          if (!w) return;
          delete self._pending[f.re];
          if (f.ok) w.resolve(f.r || {});
          else {
            var err = new Error((f.err && f.err.msg) || "Hata");
            err.code = f.err && f.err.code;
            w.reject(err);
          }
        } else if (f.ev === "game.table" && f.d && f.d.table) {
          self._setTable(f.d.table);
        } else if (f.ev === "game.rejected" && f.d) {
          self._emit("red", f.d.msg || "Bu hamle olmaz");
        }
      };
      s.onclose = function () {
        clearInterval(self._ping);
        Object.keys(self._pending).forEach(function (k) {
          self._pending[k].reject(new Error("Bağlantı kapandı"));
        });
        self._pending = {};
        if (self._closed) {
          self._emit("durum", "kapali");
          return;
        }
        // Yeniden bağlan (bilet 6 saat geçerli).
        self._emit("durum", "koptu");
        var wait = Math.min(30000, 1000 * Math.pow(2, self._retry++));
        setTimeout(function () {
          if (!self._closed) self._open().catch(function () {});
        }, wait);
      };
    });
  };

  Game.prototype._setTable = function (t) {
    if (!t) return;
    if (this.tableId && t.id !== this.tableId) return;
    this.table = t;
    this._emit("masa", t);
  };

  /** Hamle önerir. Botunuza `game.move` olayı olarak gider; cevap yeni masa olarak gelir. */
  Game.prototype.hamle = function (move) {
    return this._send("game.move", { id: this.tableId, move: move });
  };

  /** Masadan kalkar (oyun sürüyorsa çekilmiş sayılır). */
  Game.prototype.kalk = function () {
    var self = this;
    return this._send("game.leave", { id: this.tableId }).then(function (r) {
      self.kapat();
      return r;
    });
  };

  /** Masayı yeniden ister. */
  Game.prototype.yenile = function () {
    var self = this;
    return this._send("game.get", { id: this.tableId }).then(function (r) {
      self._setTable(r.table);
      return r.table;
    });
  };

  /** Bağlantıyı kapatır. */
  Game.prototype.kapat = function () {
    this._closed = true;
    clearInterval(this._ping);
    if (this._socket) this._socket.close();
  };

  /** Bu sayfadaki kişinin koltuğu (0'dan başlar) ya da izleyiciyse null. */
  Game.prototype.koltuk = function () {
    return this.table && typeof this.table.you === "number" ? this.table.you : null;
  };

  /** Sıra bu kişide mi? */
  Game.prototype.siraBende = function () {
    return !!this.table && this.table.status === "playing" && this.table.turn === this.koltuk();
  };

  Game.prototype.move = Game.prototype.hamle;
  Game.prototype.leave = Game.prototype.kalk;
  Game.prototype.refresh = Game.prototype.yenile;
  Game.prototype.close = Game.prototype.kapat;
  Game.prototype.seat = Game.prototype.koltuk;
  Game.prototype.myTurn = Game.prototype.siraBende;

  /**
   * Bağlanır. Seçenek verilmezse adres çubuğundaki #ticket=..&ws=..&id=.. okunur.
   * Döner: Promise<Game>
   */
  function baglan(opts) {
    opts = opts || readHash();
    if (!opts.ticket || !(opts.ws || opts.server)) {
      return Promise.reject(new Error("Bu sayfa Magnup içinden açılmalı (bilet yok)"));
    }
    var g = new Game(opts);
    return g._open();
  }

  var api = { baglan: baglan, connect: baglan, Game: Game, version: "1.0" };
  root.MagnupOyun = api;
  root.MagnupGame = api;
  if (typeof module === "object" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : this);
