// SPDX-License-Identifier: MIT (sdk/js/LICENSE). Your bot can use any license.
// Magnup bot library for JavaScript (magnup/1, docs: https://magnup.com/bots).
//
// One file, no build step. Works in Node 18+ (Node 22+ has WebSocket built in; on 18–21
// run `npm install ws`) and in browsers. It is an ES module: in Node save it as
// magnup.mjs, or keep magnup.js next to a package.json with {"type": "module"}.
//
//   import { Bot, option } from "./magnup.js";
//   const bot = new Bot("https://chat.example.com", "BOT_TOKEN");
//   bot.command("selam", "Selam ver", [option("kişi", "user", "Kime", { required: true })],
//     async i => i.reply(`Selam @${i.options["kişi"]}! 👋`));
//   bot.start();
//
// Every Magnup server serves this file at /sdk/magnup.js.

export const VERSION = "1.6.0";
export const PROTOCOL = "magnup/1";

/** A request the server refused. `code` is one of the error codes in BOT-API.md. */
export class MagnupError extends Error {
  constructor(code, msg) {
    super(`${code}: ${msg}`);
    this.code = code;
    this.msg = msg;
  }
}

// ---------------------------------------------------------------- builders

/** A command option. `type`: string, integer, number, boolean, user, channel, role. */
export function option(name, type = "string", description = "", { required = false, choices, min, max, hint } = {}) {
  const o = { name, type, description, required };
  if (choices) o.choices = choices.map(c => (typeof c === "object" ? c : { name: String(c), value: c }));
  if (min !== undefined) o.min = min;
  if (max !== undefined) o.max = max;
  if (hint) o.hint = hint;
  return o;
}

export const choice = (name, value) => ({ name, value });

/** A button that sends a click to the bot. `style`: primary, secondary, success, danger. */
export function button(id, label, { style = "primary", emoji, disabled = false } = {}) {
  const b = { type: "button", id, style };
  if (label) b.label = label;
  if (emoji) b.emoji = emoji;
  if (disabled) b.disabled = true;
  return b;
}

/** A button that opens an address; the bot hears nothing. */
export function linkButton(label, url, { emoji } = {}) {
  const b = { type: "button", style: "link", label, url };
  if (emoji) b.emoji = emoji;
  return b;
}

export function selectOption(label, value, { description, emoji, default: def = false } = {}) {
  const o = { label, value };
  if (description) o.description = description;
  if (emoji) o.emoji = emoji;
  if (def) o.default = true;
  return o;
}

export function select(id, options, { placeholder, min = 1, max = 1, disabled = false } = {}) {
  const s = { type: "select", id, options: options.map(o => (typeof o === "object" ? o : selectOption(String(o), String(o)))), min, max };
  if (placeholder) s.placeholder = placeholder;
  if (disabled) s.disabled = true;
  return s;
}

/** One row: up to 5 buttons, or one select menu. */
export const row = (...items) => ({ type: "row", items });

/** A card; plain objects work too. `fields`: [{name, value, inline}] or [[name, value, inline]]. */
export function embed({ title, description, color, url, fields, image, thumbnail, footer, author, ts } = {}) {
  const e = {};
  for (const [k, v] of Object.entries({ title, description, color, url, image, thumbnail, ts })) if (v !== undefined && v !== null) e[k] = v;
  if (fields) e.fields = fields.map(f => (Array.isArray(f) ? { name: f[0], value: f[1], inline: !!f[2] } : f));
  if (footer) e.footer = typeof footer === "string" ? { text: footer } : footer;
  if (author) e.author = typeof author === "string" ? { name: author } : author;
  return e;
}

function rich(base, { text, embeds, components } = {}) {
  const p = { ...base };
  if (text !== undefined) p.text = text;
  if (embeds !== undefined) p.embeds = embeds;
  if (components !== undefined) p.components = components;
  return p;
}

// Accepts reply("text") as well as reply({text, embeds, components, ephemeral}).
const parts = a => (typeof a === "string" ? { text: a } : a || {});

// ---------------------------------------------------------------- interactions

/**
 * A slash command or a click. Answer within 3 seconds with reply(), defer() or (clicks)
 * update(); follow up for 15 minutes.
 */
export class Interaction {
  constructor(bot, d) {
    this.bot = bot;
    this.raw = d;
    this.id = d.id;
    this.type = d.type; // "command" | "component"
    this.name = d.name;
    this.options = d.options || {};
    this.user = d.user || {};
    this.channel = d.channel;
    this.componentId = d.component_id;
    this.values = d.values || [];
    this.message = d.message;
    this.messageId = d.message_id;
  }

  get username() {
    return this.user.username || "";
  }

  /** A message in the channel; `{ephemeral: true}` shows it only to the user. */
  reply(a) {
    const p = parts(a);
    return this.bot.request("interaction.reply", rich({ id: this.id, ephemeral: !!p.ephemeral }, p));
  }

  /** "Bot düşünüyor…" — answer later with followup() (15 minutes). */
  defer({ ephemeral = false } = {}) {
    return this.bot.request("interaction.defer", { id: this.id, ephemeral });
  }

  followup(a) {
    const p = parts(a);
    const base = { id: this.id };
    if (p.ephemeral !== undefined) base.ephemeral = p.ephemeral;
    return this.bot.request("interaction.followup", rich(base, p));
  }

  /** Changes the message whose button was pressed (omitted parts stay). */
  update(a) {
    return this.bot.request("interaction.update", rich({ id: this.id }, parts(a)));
  }
}

// ---------------------------------------------------------------- the bot

async function socketClass() {
  if (typeof globalThis.WebSocket === "function") return globalThis.WebSocket;
  try {
    const m = await import("ws");
    return m.WebSocket || m.default;
  } catch {
    throw new Error("No WebSocket here: use Node 22+, or run `npm install ws`");
  }
}

export class Bot {
  /** `url`: the server's address (https://…, wss://…/ws). */
  constructor(url, token, { client = "magnup.js", log = console } = {}) {
    url = url.replace(/\/+$/, "");
    if (url.startsWith("http")) url = "ws" + url.slice(4);
    if (!url.endsWith("/ws")) url += "/ws";
    this.url = url;
    this.token = token;
    this.client = `${client} ${VERSION}`;
    this.log = log;
    this.me = null;
    this.ready = null;
    this._ws = null;
    this._next = 0;
    this._waiting = new Map();
    this._events = new Map();
    this._commands = new Map();
    this._components = [];
    this._stop = false;
  }

  /** Registers a slash command; `handler` gets an Interaction. */
  command(name, description, options, handler, { permission, channels } = {}) {
    if (typeof options === "function") [options, handler] = [[], options];
    const spec = { name, description, options: options || [] };
    if (permission) spec.permission = permission;
    if (channels) spec.channels = channels;
    this._commands.set(name, { spec, handler });
    return this;
  }

  /** Handles clicks on components whose id is `idOrPrefix` or starts with it plus ":". */
  component(idOrPrefix, handler) {
    this._components.push([idOrPrefix, handler]);
    return this;
  }

  /** Handles a server event ("message.new", "member.joined", "ready", or "*" for all). */
  on(event, handler) {
    if (!this._events.has(event)) this._events.set(event, []);
    this._events.get(event).push(handler);
    return this;
  }

  request(m, p = {}) {
    const ws = this._ws;
    if (!ws || ws.readyState !== 1) return Promise.reject(new MagnupError("offline", "not connected"));
    const id = ++this._next;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this._waiting.delete(id);
        reject(new MagnupError("timeout", `${m} got no answer`));
      }, 30000);
      this._waiting.set(id, { resolve, reject, timer });
      ws.send(JSON.stringify({ id, m, p }));
    });
  }

  /** Sends to "#channel" or "@user"; returns the stored message. */
  async send(target, a, { replyTo } = {}) {
    const p = rich({ target }, parts(a));
    if (replyTo) p.reply_to = replyTo;
    return (await this.request("msg.send", p)).message;
  }

  edit(id, a) {
    return this.request("msg.edit", rich({ id }, parts(a)));
  }

  react(id, emoji) {
    return this.request("msg.react", { id, emoji });
  }

  registerCommands() {
    return this.request("command.register", { commands: [...this._commands.values()].map(c => c.spec) });
  }

  /** Connects; reconnects when the connection drops. Resolves once the first `ready` came. */
  start() {
    this._stop = false;
    return new Promise((resolve, reject) => {
      let delay = 1000;
      const loop = async () => {
        while (!this._stop) {
          try {
            await this._session(() => {
              delay = 1000;
              resolve(this);
            });
          } catch (e) {
            if (e instanceof MagnupError && ["unauthorized", "suspended", "forbidden"].includes(e.code)) {
              this._stop = true;
              reject(e);
              return;
            }
            this.log?.warn?.(`magnup: ${e.message || e}`);
          }
          if (this._stop) break;
          await new Promise(r => setTimeout(r, delay + Math.random() * 1000));
          delay = Math.min(delay * 2, 60000);
        }
      };
      loop();
    });
  }

  stop() {
    this._stop = true;
    this._ws?.close();
  }

  async _session(onReady) {
    const WS = await socketClass();
    const ws = new WS(this.url);
    this._ws = ws;
    let ping;
    const closed = new Promise(resolve => {
      ws.onclose = () => {
        this._closed();
        resolve();
      };
    });
    ws.onerror = () => {};
    ws.onmessage = e => this._frame(typeof e.data === "string" ? e.data : String(e.data));
    try {
      await Promise.race([
        new Promise(resolve => (ws.onopen = resolve)),
        closed.then(() => {
          throw new Error("could not connect");
        }),
      ]);
      await this.request("hello", { protocol: PROTOCOL, client: this.client });
      await this.request("auth.resume", { token: this.token });
      if (this._commands.size) await this.registerCommands();
      ping = setInterval(() => this.request("ping").catch(() => {}), 25000);
      onReady();
      await closed;
    } finally {
      clearInterval(ping);
      if (ws.readyState < 2) ws.close();
      this._closed();
    }
  }

  _closed() {
    for (const [, w] of this._waiting) {
      clearTimeout(w.timer);
      w.reject(new MagnupError("offline", "connection closed"));
    }
    this._waiting.clear();
  }

  _frame(text) {
    let f;
    try {
      f = JSON.parse(text);
    } catch {
      return;
    }
    if ("re" in f) {
      const w = this._waiting.get(f.re);
      if (!w) return;
      this._waiting.delete(f.re);
      clearTimeout(w.timer);
      if (f.ok) w.resolve(f.r || {});
      else w.reject(new MagnupError(f.err?.code || "error", f.err?.msg || ""));
    } else if ("ev" in f) {
      this._event(f.ev, f.d || {});
    }
  }

  _run(fn, ...args) {
    Promise.resolve()
      .then(() => fn(...args))
      .catch(e => this.log?.error?.("magnup: handler failed", e));
  }

  _event(name, d) {
    if (name === "ready") {
      this.ready = d;
      this.me = d.user;
    }
    if (name === "interaction.create") this._interaction(new Interaction(this, d));
    for (const fn of [...(this._events.get(name) || []), ...(this._events.get("*") || [])]) this._run(fn, d, name);
  }

  _interaction(i) {
    let fn;
    if (i.type === "command") fn = this._commands.get(i.name)?.handler;
    else if (i.type === "component") fn = this._components.find(([k]) => i.componentId === k || (i.componentId || "").startsWith(k + ":"))?.[1];
    if (fn) this._run(fn, i);
  }
}
