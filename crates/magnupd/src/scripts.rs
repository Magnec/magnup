//! Lua scripts (karar 0048 §F): the sandbox. Only the server owner writes scripts (in the
//! panel); they react to events and use a small API. This file knows nothing about the
//! server: it runs a script against a [`Host`] that does the real work (`api_scripts.rs`),
//! so the sandbox can be tested on its own.
//!
//! The sandbox:
//! * Lua 5.4 (mlua, vendored) with only `string`, `table`, `math` and `utf8`, plus the safe
//!   parts of the base library. No `io`, `os` (only `os.time` and `os.clock`), `package`,
//!   `require`, `debug`, `coroutine`, `load`, `loadstring`, `dofile`, `loadfile`,
//!   `string.dump`, `collectgarbage` (only `"count"`); chunks load as text only (no bytecode).
//! * Every run (one event) gets a fresh Lua state: no state survives between runs except
//!   what the script keeps with `magnup.store`.
//! * Memory limit per run, instruction and wall-clock limits per run (a hook every 1000
//!   instructions). Once a limit is hit, `pcall`/`xpcall` cannot swallow it.
//! * Lua patterns (`string.find`/`match`/`gmatch`/`gsub`) take at most 10 000 bytes of text
//!   and refuse patterns whose backtracking could cost more than 2·10⁸ steps on that text
//!   (no runaway matching: the hook does not run inside C functions).
//! * Metatables with `__gc` are refused.
//! * API calls are counted per run (sends, reactions, role changes, store operations, HTTP
//!   GETs, log lines); the host adds per-minute limits.

use mlua::chunk::ChunkMode;
use mlua::{Function, HookTriggers, Lua, LuaOptions, MultiValue, StdLib, Table, Value as LuaValue, Variadic, VmState};
use serde_json::{json, Map, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Largest script.
pub const MAX_CODE: usize = 64 * 1024;
/// Largest value in the store (JSON text).
pub const MAX_VALUE: usize = 16 * 1024;
/// Longest text Lua patterns run on.
pub const MAX_PATTERN_SUBJECT: usize = 10_000;

#[derive(Clone, Debug)]
pub struct Limits {
    pub memory: usize,
    pub instructions: u64,
    pub wall: Duration,
    pub sends: u32,
    pub reactions: u32,
    pub roles: u32,
    pub store: u32,
    pub http: u32,
    pub logs: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            memory: 8 * 1024 * 1024,
            instructions: 2_000_000,
            wall: Duration::from_millis(1000),
            sends: 10,
            reactions: 20,
            roles: 5,
            store: 200,
            http: 3,
            logs: 50,
        }
    }
}

/// What the script does through `magnup.*`. Errors are Turkish sentences shown in the log.
pub trait Host {
    /// `target`: `#channel` or `@user`; `msg`: `{text, embeds?, components?, reply_to?}`.
    /// Returns the stored message (`{id, …}`).
    fn send(&mut self, target: &str, msg: &Value) -> Result<Value, String>;
    /// Answers the command or button that started this run (`private`: only the caller sees it).
    fn reply(&mut self, msg: &Value, private: bool) -> Result<Value, String>;
    /// Edits the message whose button started this run.
    fn update(&mut self, msg: &Value) -> Result<(), String>;
    fn react(&mut self, message: i64, emoji: &str) -> Result<(), String>;
    fn role(&mut self, user: &str, role: &str, add: bool) -> Result<(), String>;
    fn user(&mut self, name: &str) -> Option<Value>;
    fn store_get(&mut self, key: &str) -> Result<Option<String>, String>;
    fn store_set(&mut self, key: &str, value: Option<&str>) -> Result<(), String>;
    fn store_keys(&mut self, prefix: &str) -> Result<Vec<String>, String>;
    /// `(status, body)`; only allow-listed hosts.
    fn http_get(&mut self, url: &str) -> Result<(u16, String), String>;
    fn log(&mut self, level: &str, text: &str);
}

/// What starts a run.
#[derive(Clone, Debug)]
pub enum Event {
    /// `{id, channel, author, text, ts, thread, bot}`
    Message(Value),
    /// A private message to the script's own bot: `{id, channel: "@author", author, text,
    /// ts, bot}`.
    Dm(Value),
    /// `{name, display}`
    Join(Value),
    /// `{name, options, user, channel}`
    Command(Value),
    /// `{id, values, user, channel, message_id}`
    Button(Value),
    /// The n-th `magnup.every` (0-based).
    Timer(usize),
}

impl Event {
    pub fn kind(&self) -> &'static str {
        match self {
            Event::Message(_) => "message",
            Event::Dm(_) => "dm",
            Event::Join(_) => "join",
            Event::Command(_) => "command",
            Event::Button(_) => "button",
            Event::Timer(_) => "timer",
        }
    }
}

/// What a script registers when it loads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Registration {
    /// `message`, `dm`, `join`, `button`
    pub events: Vec<String>,
    /// Events registered with `{bots = true}` (`message`, `dm`): messages from bots too.
    pub bot_events: Vec<String>,
    /// Command specs as the Bot API's `command.register` takes them.
    pub commands: Vec<Value>,
    /// Minutes of each `magnup.every`.
    pub timers: Vec<u32>,
}

#[derive(Default)]
struct Handlers {
    /// (event, handler, also messages from bots)
    events: Vec<(String, Function, bool)>,
    commands: Vec<(Value, Function)>,
    timers: Vec<(u32, Function)>,
}

#[derive(Default)]
struct Budget {
    sends: u32,
    reactions: u32,
    roles: u32,
    store: u32,
    http: u32,
    logs: u32,
}

struct Shared {
    host: RefCell<Box<dyn Host>>,
    handlers: RefCell<Handlers>,
    budget: RefCell<Budget>,
    limits: Limits,
    /// Top-level code is running: actions are refused.
    loading: Cell<bool>,
    /// A limit was hit: nothing may catch the error any more.
    killed: RefCell<Option<String>>,
    /// Time spent waiting for HTTP (not counted against the wall-clock limit).
    paused: Cell<Duration>,
}

fn lerr(msg: impl Into<String>) -> mlua::Error {
    mlua::Error::RuntimeError(msg.into())
}

impl Shared {
    fn spend(&self, what: &str) -> mlua::Result<()> {
        if self.loading.get() {
            return Err(lerr(tx!("script.lua.top_level", what = what)));
        }
        let mut b = self.budget.borrow_mut();
        let l = &self.limits;
        let (n, max) = match what {
            "magnup.send" | "reply" => (&mut b.sends, l.sends),
            "magnup.react" => (&mut b.reactions, l.reactions),
            "magnup.role_add" | "magnup.role_remove" => (&mut b.roles, l.roles),
            "magnup.http_get" => (&mut b.http, l.http),
            _ => (&mut b.store, l.store),
        };
        *n += 1;
        if *n > max {
            return Err(lerr(tx!("script.lua.budget", what = what, max = max)));
        }
        Ok(())
    }
}

// ------------------------------------------------------------------ JSON <-> Lua

pub fn to_lua(lua: &Lua, v: &Value) -> mlua::Result<LuaValue> {
    Ok(match v {
        Value::Null => LuaValue::Nil,
        Value::Bool(b) => LuaValue::Boolean(*b),
        Value::Number(n) => match n.as_i64() {
            Some(i) => LuaValue::Integer(i),
            None => LuaValue::Number(n.as_f64().unwrap_or(0.0)),
        },
        Value::String(s) => LuaValue::String(lua.create_string(s)?),
        Value::Array(a) => {
            let t = lua.create_table()?;
            for (i, x) in a.iter().enumerate() {
                t.raw_set(i + 1, to_lua(lua, x)?)?;
            }
            LuaValue::Table(t)
        }
        Value::Object(o) => {
            let t = lua.create_table()?;
            for (k, x) in o {
                t.raw_set(k.as_str(), to_lua(lua, x)?)?;
            }
            LuaValue::Table(t)
        }
    })
}

pub fn from_lua(v: &LuaValue, depth: usize) -> mlua::Result<Value> {
    if depth > 20 {
        return Err(lerr(tx!("script.lua.table_deep")));
    }
    Ok(match v {
        LuaValue::Nil => Value::Null,
        LuaValue::Boolean(b) => json!(b),
        LuaValue::Integer(i) => json!(i),
        LuaValue::Number(n) => {
            if n.is_finite() {
                json!(n)
            } else {
                Value::Null
            }
        }
        LuaValue::String(s) => Value::String(s.to_string_lossy()),
        LuaValue::Table(t) => {
            let n = t.raw_len();
            let mut count = 0usize;
            for pair in t.clone().pairs::<LuaValue, LuaValue>() {
                pair?;
                count += 1;
                if count > 10_000 {
                    return Err(lerr(tx!("script.lua.table_big")));
                }
            }
            if n > 0 && count == n {
                let mut a = Vec::with_capacity(n);
                for i in 1..=n {
                    a.push(from_lua(&t.raw_get::<LuaValue>(i)?, depth + 1)?);
                }
                Value::Array(a)
            } else {
                let mut o = Map::new();
                for pair in t.clone().pairs::<LuaValue, LuaValue>() {
                    let (k, x) = pair?;
                    let key = match &k {
                        LuaValue::String(s) => s.to_string_lossy(),
                        LuaValue::Integer(i) => i.to_string(),
                        LuaValue::Number(f) => f.to_string(),
                        _ => continue,
                    };
                    if matches!(x, LuaValue::Function(_)) {
                        continue;
                    }
                    o.insert(key, from_lua(&x, depth + 1)?);
                }
                Value::Object(o)
            }
        }
        LuaValue::Function(_) => Value::Null,
        _ => return Err(lerr(tx!("script.lua.not_text"))),
    })
}

/// A message argument: a string or `{text, embeds, components}`.
fn message_arg(v: &LuaValue) -> mlua::Result<Value> {
    match v {
        LuaValue::String(s) => Ok(json!({"text": s.to_string_lossy()})),
        LuaValue::Integer(_) | LuaValue::Number(_) => Ok(json!({"text": from_lua(v, 0)?.to_string()})),
        LuaValue::Table(_) => {
            let x = from_lua(v, 0)?;
            if !x.is_object() {
                return Err(lerr(tx!("script.lua.message_table")));
            }
            Ok(x)
        }
        _ => Err(lerr(tx!("script.lua.message"))),
    }
}

// ------------------------------------------------------------------ patterns

/// Is this Lua pattern safe to run on a text of `len` bytes? Backtracking can cost about
/// `len ^ repetitions` (`*`, `+`, `-`, and back-references `%1`–`%9`) times
/// `2 ^ optionals` (`?`) for one start position; a pattern not anchored with `^` is tried
/// at every start position, which adds a factor of `len` (divided by `repetitions + 1`,
/// as later starts have less text left). That must stay under 2·10⁸ steps: the matching
/// runs in C, where the script's time limit cannot stop it.
pub fn pattern_ok(p: &[u8], len: usize) -> bool {
    if p.len() > 200 {
        return false;
    }
    let anchored = p.first() == Some(&b'^');
    let (mut reps, mut optional) = (0, 0);
    let mut i = 0;
    while i < p.len() {
        match p[i] {
            b'%' => {
                i += 1;
                if p.get(i).is_some_and(|c| (b'1'..=b'9').contains(c)) {
                    reps += 1;
                }
            }
            b'[' => {
                // A set: skip to its closing bracket.
                i += 1;
                if i < p.len() && p[i] == b'^' {
                    i += 1;
                }
                if i < p.len() && p[i] == b']' {
                    i += 1;
                }
                while i < p.len() && p[i] != b']' {
                    if p[i] == b'%' {
                        i += 1;
                    }
                    i += 1;
                }
            }
            b'*' | b'+' | b'-' if i > 0 => reps += 1,
            b'?' => optional += 1,
            _ => {}
        }
        i += 1;
    }
    if optional > 16 {
        return false;
    }
    let n = len.max(1) as f64;
    let per_start = n.powi(reps.max(1)) * 2f64.powi(optional);
    let cost = if anchored { per_start } else { per_start * n / f64::from(reps.max(1) + 1) };
    cost <= 2e8
}

fn guard_patterns(lua: &Lua) -> mlua::Result<()> {
    let string: Table = lua.globals().get("string")?;
    for name in ["find", "match", "gmatch", "gsub"] {
        let orig: Function = string.get(name)?;
        let f = lua.create_function(move |_, args: MultiValue| {
            let subject = args.front().and_then(|v| match v {
                LuaValue::String(s) => Some(s.as_bytes().len()),
                _ => None,
            });
            if subject.unwrap_or(0) > MAX_PATTERN_SUBJECT {
                return Err(lerr(tx!("script.lua.pattern_subject", name = name, max = MAX_PATTERN_SUBJECT)));
            }
            let plain = name == "find" && args.get(3).is_some_and(|v| matches!(v, LuaValue::Boolean(true)));
            if let Some(LuaValue::String(p)) = args.get(1) {
                if !plain && !pattern_ok(&p.as_bytes(), subject.unwrap_or(0)) {
                    return Err(lerr(tx!("script.lua.pattern_complex", name = name)));
                }
            }
            orig.call::<MultiValue>(args)
        })?;
        string.raw_set(name, f)?;
    }
    string.raw_set("dump", LuaValue::Nil)?;
    Ok(())
}

// ------------------------------------------------------------------ the environment

fn build(code: &str, host: Box<dyn Host>, limits: &Limits) -> Result<(Lua, Rc<Shared>), String> {
    if code.len() > MAX_CODE {
        return Err(tx!("script.err.size", kib = MAX_CODE / 1024));
    }
    let lua = Lua::new_with(
        StdLib::TABLE | StdLib::STRING | StdLib::MATH | StdLib::UTF8,
        LuaOptions::default(),
    )
    .map_err(|e| e.to_string())?;
    lua.set_memory_limit(limits.memory).map_err(|e| e.to_string())?;
    let shared = Rc::new(Shared {
        host: RefCell::new(host),
        handlers: RefCell::new(Handlers::default()),
        budget: RefCell::new(Budget::default()),
        limits: limits.clone(),
        loading: Cell::new(true),
        killed: RefCell::new(None),
        paused: Cell::new(Duration::ZERO),
    });
    // Instruction and time limits.
    {
        let sh = shared.clone();
        let started = Instant::now();
        let count = Cell::new(0u64);
        let (max, wall) = (limits.instructions, limits.wall);
        lua.set_hook(HookTriggers::new().every_nth_instruction(1000), move |_, _| {
            count.set(count.get() + 1000);
            if let Some(k) = sh.killed.borrow().as_ref() {
                return Err(lerr(k.clone()));
            }
            let why = if count.get() > max {
                Some(tx!("script.lua.instructions", millions = max / 1_000_000))
            } else if started.elapsed().saturating_sub(sh.paused.get()) > wall {
                Some(tx!("script.lua.time", ms = wall.as_millis() as u64))
            } else {
                None
            };
            match why {
                Some(w) => {
                    *sh.killed.borrow_mut() = Some(w.clone());
                    Err(lerr(w))
                }
                None => Ok(VmState::Continue),
            }
        })
        .map_err(|e| e.to_string())?;
    }
    install(&lua, &shared).map_err(|e| e.to_string())?;
    Ok((lua, shared))
}

fn install(lua: &Lua, sh: &Rc<Shared>) -> mlua::Result<()> {
    let g = lua.globals();
    for name in [
        "dofile",
        "loadfile",
        "load",
        "loadstring",
        "require",
        "module",
        "package",
        "debug",
        "io",
        "os",
        "coroutine",
        "collectgarbage",
    ] {
        g.raw_set(name, LuaValue::Nil)?;
    }
    guard_patterns(lua)?;
    // collectgarbage("count") only.
    g.raw_set(
        "collectgarbage",
        lua.create_function(|lua, opt: Option<String>| match opt.as_deref() {
            Some("count") => Ok(LuaValue::Number(lua.used_memory() as f64 / 1024.0)),
            _ => Err(lerr(tx!("script.lua.collectgarbage"))),
        })?,
    )?;
    // os.time and os.clock only.
    let os = lua.create_table()?;
    os.raw_set("time", lua.create_function(|_, ()| Ok(crate::util::now_ms() / 1000))?)?;
    let started = Instant::now();
    os.raw_set(
        "clock",
        lua.create_function(move |_, ()| Ok(started.elapsed().as_secs_f64()))?,
    )?;
    g.raw_set("os", os)?;
    // No finalisers.
    let setmt: Function = g.get("setmetatable")?;
    g.raw_set(
        "setmetatable",
        lua.create_function(move |_, (t, mt): (LuaValue, LuaValue)| {
            if let LuaValue::Table(m) = &mt {
                if m.raw_get::<LuaValue>("__gc")? != LuaValue::Nil {
                    return Err(lerr(tx!("script.lua.gc")));
                }
            }
            setmt.call::<LuaValue>((t, mt))
        })?,
    )?;
    // pcall/xpcall cannot catch a limit.
    for name in ["pcall", "xpcall"] {
        let orig: Function = g.get(name)?;
        let s = sh.clone();
        g.raw_set(
            name,
            lua.create_function(move |_, args: MultiValue| {
                let r = orig.call::<MultiValue>(args)?;
                if let Some(k) = s.killed.borrow().as_ref() {
                    return Err(lerr(k.clone()));
                }
                Ok(r)
            })?,
        )?;
    }
    // print → log
    let s = sh.clone();
    let print = lua.create_function(move |_, args: Variadic<LuaValue>| log_line(&s, "info", &args))?;
    g.raw_set("print", print.clone())?;

    let m = lua.create_table()?;
    m.raw_set("log", print)?;
    let s = sh.clone();
    m.raw_set(
        "warn",
        lua.create_function(move |_, args: Variadic<LuaValue>| log_line(&s, "warn", &args))?,
    )?;
    m.raw_set("time", lua.create_function(|_, ()| Ok(crate::util::now_ms()))?)?;

    // magnup.on(event, fn [, {bots = true}])
    let s = sh.clone();
    m.raw_set(
        "on",
        lua.create_function(move |_, (ev, f, opts): (String, Function, Option<Table>)| {
            if !s.loading.get() {
                return Err(lerr(tx!("script.lua.top_only", what = "magnup.on")));
            }
            if !matches!(ev.as_str(), "message" | "dm" | "join" | "button") {
                return Err(lerr(tx!("script.lua.unknown_event", event = ev)));
            }
            let mut bots = false;
            if let Some(o) = opts {
                for pair in o.pairs::<LuaValue, LuaValue>() {
                    let (k, v) = pair?;
                    match (k.as_string().and_then(|x| x.to_str().ok().map(|x| x.to_string())).as_deref(), v) {
                        (Some("bots"), LuaValue::Boolean(b)) => bots = b,
                        (Some("bots"), _) => return Err(lerr(tx!("script.lua.on_bots"))),
                        _ => return Err(lerr(tx!("script.lua.on_option"))),
                    }
                }
            }
            if bots && !matches!(ev.as_str(), "message" | "dm") {
                return Err(lerr(tx!("script.lua.on_bots_events")));
            }
            s.handlers.borrow_mut().events.push((ev, f, bots));
            Ok(())
        })?,
    )?;
    // magnup.command{name=, description=, options=, run=} or magnup.command(name, description, [options], fn)
    let s = sh.clone();
    m.raw_set(
        "command",
        lua.create_function(move |_, args: MultiValue| {
            if !s.loading.get() {
                return Err(lerr(tx!("script.lua.top_only", what = "magnup.command")));
            }
            let (spec, f) = match (args.front(), args.get(1)) {
                (Some(LuaValue::Table(t)), _) => {
                    let f: Function = t
                        .raw_get("run")
                        .map_err(|_| lerr(tx!("script.lua.command_run")))?;
                    let mut spec = Map::new();
                    for k in ["name", "description", "options", "permission", "channels"] {
                        let v = from_lua(&t.raw_get::<LuaValue>(k)?, 0)?;
                        if !v.is_null() {
                            spec.insert(k.into(), v);
                        }
                    }
                    (Value::Object(spec), f)
                }
                (Some(LuaValue::String(n)), Some(LuaValue::String(d))) => {
                    let (opts, f) = match (args.get(2), args.get(3)) {
                        (Some(LuaValue::Function(f)), _) => (Value::Array(vec![]), f.clone()),
                        (Some(o @ LuaValue::Table(_)), Some(LuaValue::Function(f))) => (from_lua(o, 0)?, f.clone()),
                        _ => return Err(lerr(tx!("script.lua.command_usage"))),
                    };
                    (
                        json!({"name": n.to_string_lossy(), "description": d.to_string_lossy(), "options": opts}),
                        f,
                    )
                }
                _ => return Err(lerr(tx!("script.lua.command_usage"))),
            };
            if s.handlers.borrow().commands.len() >= 25 {
                return Err(lerr(tx!("script.lua.commands_max")));
            }
            s.handlers.borrow_mut().commands.push((spec, f));
            Ok(())
        })?,
    )?;
    // magnup.every(minutes, fn)
    let s = sh.clone();
    m.raw_set(
        "every",
        lua.create_function(move |_, (minutes, f): (i64, Function)| {
            if !s.loading.get() {
                return Err(lerr(tx!("script.lua.top_only", what = "magnup.every")));
            }
            if !(1..=10_080).contains(&minutes) {
                return Err(lerr(tx!("script.lua.every_minutes")));
            }
            if s.handlers.borrow().timers.len() >= 10 {
                return Err(lerr(tx!("script.lua.timers_max")));
            }
            s.handlers.borrow_mut().timers.push((minutes as u32, f));
            Ok(())
        })?,
    )?;
    // magnup.send(target, msg)
    let s = sh.clone();
    m.raw_set(
        "send",
        lua.create_function(move |lua, (target, msg): (String, LuaValue)| {
            s.spend("magnup.send")?;
            let body = message_arg(&msg)?;
            let r = s.host.borrow_mut().send(&target, &body).map_err(lerr)?;
            to_lua(lua, &r)
        })?,
    )?;
    let s = sh.clone();
    m.raw_set(
        "react",
        lua.create_function(move |_, (id, emoji): (i64, String)| {
            s.spend("magnup.react")?;
            s.host.borrow_mut().react(id, &emoji).map_err(lerr)
        })?,
    )?;
    for (name, add) in [("role_add", true), ("role_remove", false)] {
        let s = sh.clone();
        m.raw_set(
            name,
            lua.create_function(move |_, (user, role): (String, String)| {
                s.spend(if add { "magnup.role_add" } else { "magnup.role_remove" })?;
                s.host
                    .borrow_mut()
                    .role(user.trim_start_matches('@'), &role, add)
                    .map_err(lerr)
            })?,
        )?;
    }
    let s = sh.clone();
    m.raw_set(
        "user",
        lua.create_function(move |lua, name: String| {
            s.spend("magnup.user")?;
            let u = s.host.borrow_mut().user(name.trim_start_matches('@'));
            match u {
                Some(v) => to_lua(lua, &v),
                None => Ok(LuaValue::Nil),
            }
        })?,
    )?;
    let s = sh.clone();
    m.raw_set(
        "http_get",
        lua.create_function(move |lua, url: String| {
            s.spend("magnup.http_get")?;
            let t0 = Instant::now();
            let r = s.host.borrow_mut().http_get(&url);
            s.paused.set(s.paused.get() + t0.elapsed());
            let (status, body) = r.map_err(lerr)?;
            let t = lua.create_table()?;
            t.raw_set("status", status)?;
            t.raw_set("body", body)?;
            Ok(t)
        })?,
    )?;
    // magnup.store
    let store = lua.create_table()?;
    let s = sh.clone();
    store.raw_set(
        "get",
        lua.create_function(move |lua, key: String| {
            s.spend("magnup.store.get")?;
            match s.host.borrow_mut().store_get(&key).map_err(lerr)? {
                Some(text) => to_lua(lua, &serde_json::from_str::<Value>(&text).unwrap_or(Value::Null)),
                None => Ok(LuaValue::Nil),
            }
        })?,
    )?;
    let s = sh.clone();
    store.raw_set(
        "set",
        lua.create_function(move |_, (key, v): (String, LuaValue)| {
            s.spend("magnup.store.set")?;
            if key.is_empty() || key.chars().count() > 100 {
                return Err(lerr(tx!("script.lua.kv_key")));
            }
            let j = from_lua(&v, 0)?;
            if j.is_null() {
                return s.host.borrow_mut().store_set(&key, None).map_err(lerr);
            }
            let text = j.to_string();
            if text.len() > MAX_VALUE {
                return Err(lerr(tx!("script.lua.kv_value", kib = MAX_VALUE / 1024)));
            }
            s.host.borrow_mut().store_set(&key, Some(&text)).map_err(lerr)
        })?,
    )?;
    let s = sh.clone();
    store.raw_set(
        "delete",
        lua.create_function(move |_, key: String| {
            s.spend("magnup.store.delete")?;
            s.host.borrow_mut().store_set(&key, None).map_err(lerr)
        })?,
    )?;
    let s = sh.clone();
    store.raw_set(
        "keys",
        lua.create_function(move |lua, prefix: Option<String>| {
            s.spend("magnup.store.keys")?;
            let keys = s
                .host
                .borrow_mut()
                .store_keys(prefix.as_deref().unwrap_or(""))
                .map_err(lerr)?;
            to_lua(lua, &json!(keys))
        })?,
    )?;
    m.raw_set("store", store)?;
    // magnup.json
    let js = lua.create_table()?;
    js.raw_set(
        "encode",
        lua.create_function(|_, v: LuaValue| Ok(from_lua(&v, 0)?.to_string()))?,
    )?;
    js.raw_set(
        "decode",
        lua.create_function(|lua, t: String| {
            if t.len() > 1024 * 1024 {
                return Err(lerr(tx!("script.lua.text_long")));
            }
            let v: Value = serde_json::from_str(&t).map_err(|e| lerr(tx!("script.lua.json", detail = e.to_string())))?;
            to_lua(lua, &v)
        })?,
    )?;
    m.raw_set("json", js)?;
    g.raw_set("magnup", m)?;
    Ok(())
}

fn log_line(s: &Rc<Shared>, level: &str, args: &Variadic<LuaValue>) -> mlua::Result<()> {
    {
        let mut b = s.budget.borrow_mut();
        b.logs += 1;
        if b.logs > s.limits.logs {
            return Ok(());
        }
    }
    let parts: Vec<String> = args
        .iter()
        .map(|v| match v {
            LuaValue::String(x) => x.to_string_lossy(),
            LuaValue::Nil => "nil".into(),
            LuaValue::Boolean(b) => b.to_string(),
            LuaValue::Integer(i) => i.to_string(),
            LuaValue::Number(n) => n.to_string(),
            LuaValue::Table(_) => from_lua(v, 0).map(|j| j.to_string()).unwrap_or_else(|_| "table".into()),
            other => other.type_name().to_string(),
        })
        .collect();
    let text: String = parts.join(" ").chars().take(1000).collect();
    s.host.borrow_mut().log(level, &text);
    Ok(())
}

/// The context table handed to a command or button handler, with `reply`, `reply_private`
/// and (buttons) `update`.
fn context(lua: &Lua, sh: &Rc<Shared>, data: &Value, button: bool) -> mlua::Result<LuaValue> {
    let LuaValue::Table(t) = to_lua(lua, data)? else {
        return Err(lerr(tx!("script.lua.no_context")));
    };
    for (name, private) in [("reply", false), ("reply_private", true)] {
        let s = sh.clone();
        t.raw_set(
            name,
            lua.create_function(move |lua, (_me, msg): (LuaValue, LuaValue)| {
                s.spend("reply")?;
                let body = message_arg(&msg)?;
                let r = s.host.borrow_mut().reply(&body, private).map_err(lerr)?;
                to_lua(lua, &r)
            })?,
        )?;
    }
    if button {
        let s = sh.clone();
        t.raw_set(
            "update",
            lua.create_function(move |_, (_me, msg): (LuaValue, LuaValue)| {
                s.spend("reply")?;
                let body = message_arg(&msg)?;
                s.host.borrow_mut().update(&body).map_err(lerr)
            })?,
        )?;
    }
    Ok(LuaValue::Table(t))
}

/// A message table with `reply` and `react` (`reply` writes to `data.channel`: the
/// channel, or `@author` for a private message).
fn message_table(lua: &Lua, sh: &Rc<Shared>, data: &Value) -> mlua::Result<LuaValue> {
    let LuaValue::Table(t) = to_lua(lua, data)? else {
        return Err(lerr("mesaj yok"));
    };
    let (channel, id) = (
        data["channel"].as_str().unwrap_or("").to_string(),
        data["id"].as_i64().unwrap_or(0),
    );
    let s = sh.clone();
    let ch = channel.clone();
    t.raw_set(
        "reply",
        lua.create_function(move |lua, (_me, msg): (LuaValue, LuaValue)| {
            s.spend("magnup.send")?;
            let mut body = message_arg(&msg)?;
            body["reply_to"] = json!(id);
            let r = s.host.borrow_mut().send(&ch, &body).map_err(lerr)?;
            to_lua(lua, &r)
        })?,
    )?;
    let s = sh.clone();
    t.raw_set(
        "react",
        lua.create_function(move |_, (_me, emoji): (LuaValue, String)| {
            s.spend("magnup.react")?;
            s.host.borrow_mut().react(id, &emoji).map_err(lerr)
        })?,
    )?;
    Ok(LuaValue::Table(t))
}

/// Error text without mlua's stack traceback noise.
fn clean_error(e: &mlua::Error, sh: &Shared) -> String {
    if let Some(k) = sh.killed.borrow().as_ref() {
        return k.clone();
    }
    let raw = match e {
        mlua::Error::MemoryError(_) => {
            return tx!("script.lua.memory", mib = sh.limits.memory / 1024 / 1024)
        }
        mlua::Error::CallbackError { cause, .. } => return clean_error(cause, sh),
        mlua::Error::SyntaxError { message, .. } => message.clone(),
        mlua::Error::RuntimeError(m) => m.clone(),
        other => other.to_string(),
    };
    let first = raw.lines().next().unwrap_or("").trim().to_string();
    if first.contains("not enough memory") {
        return tx!("script.lua.memory", mib = sh.limits.memory / 1024 / 1024);
    }
    // "script:3: attempt to …" → "Line 3: attempt to …" in the reader's language.
    let first = match first.strip_prefix("script:").and_then(|r| r.split_once(':')).filter(|(n, _)| n.parse::<u32>().is_ok()) {
        Some((n, rest)) => format!("{} {}", tx!("script.lua.line", line = n), rest.trim()),
        None => first,
    };
    first.chars().take(500).collect()
}

fn load(lua: &Lua, sh: &Rc<Shared>, code: &str) -> Result<(), String> {
    let r = lua.load(code).set_name("=script").set_mode(ChunkMode::Text).exec();
    sh.loading.set(false);
    r.map_err(|e| clean_error(&e, sh))
}

/// Loads a script and says what it registers (commands, events, timers). Actions are
/// refused while loading.
pub fn register(code: &str, host: Box<dyn Host>, limits: &Limits) -> Result<Registration, String> {
    let (lua, sh) = build(code, host, limits)?;
    load(&lua, &sh, code)?;
    let h = sh.handlers.borrow();
    let mut events: Vec<String> = Vec::new();
    let mut bot_events: Vec<String> = Vec::new();
    for (e, _, bots) in &h.events {
        if !events.contains(e) {
            events.push(e.clone());
        }
        if *bots && !bot_events.contains(e) {
            bot_events.push(e.clone());
        }
    }
    Ok(Registration {
        events,
        bot_events,
        commands: h.commands.iter().map(|(s, _)| s.clone()).collect(),
        timers: h.timers.iter().map(|(m, _)| *m).collect(),
    })
}

/// Runs a script for one event. `Ok(false)`: the script has no handler for it.
pub fn run(code: &str, event: &Event, host: Box<dyn Host>, limits: &Limits) -> Result<bool, String> {
    let limits = limits.clone();
    let code = code.to_string();
    let event = event.clone();
    // A panic anywhere in here must not take the server down.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        run_inner(&code, &event, host, &limits)
    }))
    .unwrap_or_else(|_| Err(tx!("script.lua.panic")))
}

fn run_inner(code: &str, event: &Event, host: Box<dyn Host>, limits: &Limits) -> Result<bool, String> {
    let (lua, sh) = build(code, host, limits)?;
    load(&lua, &sh, code)?;
    let call =
        |f: &Function, arg: LuaValue| -> Result<(), String> { f.call::<()>(arg).map_err(|e| clean_error(&e, &sh)) };
    let handlers: Vec<Function>;
    let mut ran = false;
    match event {
        Event::Message(d) | Event::Dm(d) | Event::Join(d) | Event::Button(d) => {
            let kind = event.kind();
            // A bot's message only reaches handlers registered with `{bots = true}`.
            let from_bot = d["bot"].as_bool().unwrap_or(false);
            handlers = sh
                .handlers
                .borrow()
                .events
                .iter()
                .filter(|(e, _, bots)| e == kind && (*bots || !from_bot))
                .map(|(_, f, _)| f.clone())
                .collect();
            for f in &handlers {
                let arg = match event {
                    Event::Message(_) | Event::Dm(_) => message_table(&lua, &sh, d),
                    Event::Button(_) => context(&lua, &sh, d, true),
                    _ => to_lua(&lua, d),
                }
                .map_err(|e| clean_error(&e, &sh))?;
                call(f, arg)?;
                ran = true;
            }
        }
        Event::Command(d) => {
            let name = d["name"].as_str().unwrap_or("");
            let f = sh
                .handlers
                .borrow()
                .commands
                .iter()
                .find(|(s, _)| s["name"].as_str() == Some(name))
                .map(|(_, f)| f.clone());
            if let Some(f) = f {
                let arg = context(&lua, &sh, d, false).map_err(|e| clean_error(&e, &sh))?;
                call(&f, arg)?;
                ran = true;
            }
        }
        Event::Timer(i) => {
            let f = sh.handlers.borrow().timers.get(*i).map(|(_, f)| f.clone());
            if let Some(f) = f {
                call(&f, LuaValue::Nil)?;
                ran = true;
            }
        }
    }
    Ok(ran)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::PipeTr;
    use std::sync::{Arc, Mutex};

    /// Records what the script did.
    #[derive(Default, Clone)]
    struct Rec(
        Arc<Mutex<Vec<String>>>,
        Arc<Mutex<std::collections::HashMap<String, String>>>,
    );

    impl Host for Rec {
        fn send(&mut self, target: &str, msg: &Value) -> Result<Value, String> {
            self.0
                .lock()
                .unwrap()
                .push(format!("send {target} {}", msg["text"].as_str().unwrap_or("")));
            Ok(json!({"id": 7}))
        }
        fn reply(&mut self, msg: &Value, private: bool) -> Result<Value, String> {
            self.0.lock().unwrap().push(format!(
                "reply{} {}",
                if private { "-private" } else { "" },
                msg["text"].as_str().unwrap_or("")
            ));
            Ok(json!({}))
        }
        fn update(&mut self, msg: &Value) -> Result<(), String> {
            self.0
                .lock()
                .unwrap()
                .push(format!("update {}", msg["text"].as_str().unwrap_or("")));
            Ok(())
        }
        fn react(&mut self, id: i64, emoji: &str) -> Result<(), String> {
            self.0.lock().unwrap().push(format!("react {id} {emoji}"));
            Ok(())
        }
        fn role(&mut self, user: &str, role: &str, add: bool) -> Result<(), String> {
            self.0.lock().unwrap().push(format!("role {user} {role} {add}"));
            Ok(())
        }
        fn user(&mut self, name: &str) -> Option<Value> {
            Some(json!({"name": name}))
        }
        fn store_get(&mut self, key: &str) -> Result<Option<String>, String> {
            Ok(self.1.lock().unwrap().get(key).cloned())
        }
        fn store_set(&mut self, key: &str, value: Option<&str>) -> Result<(), String> {
            match value {
                Some(v) => self.1.lock().unwrap().insert(key.into(), v.into()),
                None => self.1.lock().unwrap().remove(key),
            };
            Ok(())
        }
        fn store_keys(&mut self, prefix: &str) -> Result<Vec<String>, String> {
            Ok(self
                .1
                .lock()
                .unwrap()
                .keys()
                .filter(|k| k.starts_with(prefix))
                .cloned()
                .collect())
        }
        fn http_get(&mut self, _url: &str) -> Result<(u16, String), String> {
            Err("izin yok".into())
        }
        fn log(&mut self, level: &str, text: &str) {
            self.0.lock().unwrap().push(format!("log {level} {text}"));
        }
    }

    fn msg(text: &str) -> Event {
        Event::Message(json!({"id": 5, "channel": "#genel", "author": "ece", "text": text, "ts": 1}))
    }

    fn quick() -> Limits {
        Limits {
            wall: Duration::from_millis(500),
            ..Limits::default()
        }
    }

    #[test]
    fn registers_and_runs() {
        let code = r##"
            magnup.on("message", function(m)
              if m.text == "selam" then m:reply("Selam " .. m.author) m:react("👋") end
            end)
            magnup.command("sayaç", "Sayar", function(ctx)
              local n = (magnup.store.get("n") or 0) + 1
              magnup.store.set("n", n)
              ctx:reply("sayı " .. n)
            end)
            magnup.every(5, function() magnup.send("#genel", "tık") end)
        "##;
        let rec = Rec::default();
        let reg = register(code, Box::new(rec.clone()), &quick()).unwrap();
        assert_eq!(reg.events, vec!["message"]);
        assert_eq!(reg.commands[0]["name"], "sayaç");
        assert_eq!(reg.timers, vec![5]);
        assert!(run(code, &msg("selam"), Box::new(rec.clone()), &quick()).unwrap());
        run(
            code,
            &Event::Command(json!({"name": "sayaç", "options": {}, "user": "ece", "channel": "#genel"})),
            Box::new(rec.clone()),
            &quick(),
        )
        .unwrap();
        run(
            code,
            &Event::Command(json!({"name": "sayaç", "options": {}, "user": "ece", "channel": "#genel"})),
            Box::new(rec.clone()),
            &quick(),
        )
        .unwrap();
        run(code, &Event::Timer(0), Box::new(rec.clone()), &quick()).unwrap();
        assert!(!run(
            code,
            &Event::Join(json!({"name": "x"})),
            Box::new(rec.clone()),
            &quick()
        )
        .unwrap());
        let log = rec.0.lock().unwrap().clone();
        assert_eq!(
            log,
            vec![
                "send #genel Selam ece",
                "react 5 👋",
                "reply sayı 1",
                "reply sayı 2",
                "send #genel tık"
            ]
        );
    }

    #[test]
    fn forbidden_libraries_are_missing() {
        for code in [
            "os.execute('true')",
            "io.open('/etc/passwd')",
            "require('os')",
            "debug.getinfo(1)",
            "load('return 1')()",
            "loadstring('return 1')()",
            "dofile('/etc/passwd')",
            "loadfile('/etc/passwd')",
            "string.dump(print)",
            "package.loadlib('x', 'y')",
            "coroutine.create(print)",
            "collectgarbage('stop')",
            "os.getenv('HOME')",
            "setmetatable({}, {__gc = function() end})",
        ] {
            let r = register(code, Box::new(Rec::default()), &quick());
            assert!(r.is_err(), "{code} should fail");
        }
        // Bytecode is refused even when handed over directly.
        let r = register("\x1bLua\x54\x00", Box::new(Rec::default()), &quick());
        assert!(r.is_err());
        // What is left works.
        register("local t = {} table.insert(t, math.floor(2.5)) assert(#t == 1) assert(utf8.len('ğüş') == 3) assert(os.time() > 0)", Box::new(Rec::default()), &quick()).unwrap();
    }

    #[test]
    fn infinite_loops_stop() {
        let t0 = Instant::now();
        let e = register("while true do end", Box::new(Rec::default()), &quick()).unwrap_err();
        assert!(e.pipe_tr().contains("sınırını aştı"), "{e}");
        // pcall cannot swallow the limit.
        let e = register(
            "while true do pcall(function() while true do end end) end",
            Box::new(Rec::default()),
            &quick(),
        )
        .unwrap_err();
        assert!(e.pipe_tr().contains("sınırını aştı"), "{e}");
        let e = run(
            "magnup.on('message', function() local x = 0 while true do x = x + 1 end end)",
            &msg("a"),
            Box::new(Rec::default()),
            &quick(),
        )
        .unwrap_err();
        assert!(e.pipe_tr().contains("sınırını aştı"), "{e}");
        assert!(t0.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn memory_limit() {
        let lim = Limits {
            memory: 2 * 1024 * 1024,
            ..quick()
        };
        let e = register(
            "local t = {} for i = 1, 1e7 do t[i] = string.rep('x', 100) .. i end",
            Box::new(Rec::default()),
            &lim,
        )
        .unwrap_err();
        assert!(e.pipe_tr().contains("bellek"), "{e}");
        let e = register("local s = string.rep('x', 1e9)", Box::new(Rec::default()), &lim).unwrap_err();
        assert!(e.pipe_tr().contains("bellek"), "{e}");
    }

    #[test]
    fn api_limits_per_run() {
        let rec = Rec::default();
        let code = "magnup.on('message', function() for i = 1, 50 do magnup.send('#genel', 'x' .. i) end end)";
        let e = run(code, &msg("a"), Box::new(rec.clone()), &quick()).unwrap_err();
        assert!(e.pipe_tr().contains("en çok 10"), "{e}");
        assert_eq!(rec.0.lock().unwrap().len(), 10);
        // Actions at the top level are refused.
        let e = register("magnup.send('#genel', 'x')", Box::new(Rec::default()), &quick()).unwrap_err();
        assert!(e.pipe_tr().contains("en üst düzey"), "{e}");
    }

    #[test]
    fn patterns_are_guarded() {
        assert!(pattern_ok(b"^(%w+)%s+(.*)$", 400));
        assert!(!pattern_ok(b"^(%w+)%s+(.*)$", 4000));
        assert!(!pattern_ok(b"a.-b.-c.-d", 1000));
        assert!(pattern_ok(b".-x", 10_000));
        assert!(pattern_ok(b"[a-z-]+", 10_000));
        // Unanchored patterns are tried at every start position.
        assert!(!pattern_ok(b"a.-b.-c", 4000));
        assert!(!pattern_ok(b"(.+) (.+)!", 4000));
        assert!(pattern_ok(b"^a.-b.-c", 400));
        assert!(pattern_ok(b"a.-b.-c", 400));
        // A back-reference costs like a repetition.
        assert!(!pattern_ok(b"^(%w+)%1(.-)%1", 1000));
        let e = register(
            "local s = string.rep('a', 5000) .. 'x' return s:find('.-.-.-.-b')",
            Box::new(Rec::default()),
            &quick(),
        )
        .unwrap_err();
        assert!(e.pipe_tr().contains("desen"), "{e}");
        let e = register("string.rep('a', 20000):find('a')", Box::new(Rec::default()), &quick()).unwrap_err();
        assert!(e.pipe_tr().contains("bayt"), "{e}");
        register(
            "assert(('selam dünya'):match('^(%S+)') == 'selam') assert(('a.b'):find('.', 1, true) == 2)",
            Box::new(Rec::default()),
            &quick(),
        )
        .unwrap();
    }

    #[test]
    fn errors_are_reported_not_thrown() {
        let e = register("local x = nil; x.y = 1", Box::new(Rec::default()), &quick()).unwrap_err();
        assert!(e.pipe_tr().contains("Satır"), "{e}");
        let e = register("this is not lua", Box::new(Rec::default()), &quick()).unwrap_err();
        assert!(!e.is_empty());
        let e = run(
            "magnup.on('message', function() error('kendi hatam') end)",
            &msg("a"),
            Box::new(Rec::default()),
            &quick(),
        )
        .unwrap_err();
        assert!(e.contains("kendi hatam"), "{e}");
    }

    #[test]
    fn json_round_trip() {
        let rec = Rec::default();
        run(
            "magnup.on('message', function(m) local t = magnup.json.decode('{\"a\":[1,2,{\"b\":true}]}') magnup.send('#x', magnup.json.encode(t.a[3])) end)",
            &msg("a"),
            Box::new(rec.clone()),
            &quick(),
        )
        .unwrap();
        assert_eq!(rec.0.lock().unwrap()[0], "send #x {\"b\":true}");
    }

    #[test]
    fn bot_messages_and_private_messages() {
        let code = r##"
            magnup.on("message", function(m) magnup.send("#log", "kişi " .. m.author) end)
            magnup.on("message", function(m) magnup.send("#log", "herkes " .. m.author .. " " .. tostring(m.bot)) end, {bots = true})
            magnup.on("dm", function(m) m:reply("aldım: " .. m.text) end)
        "##;
        let rec = Rec::default();
        let reg = register(code, Box::new(rec.clone()), &quick()).unwrap();
        assert_eq!(reg.events, vec!["message", "dm"]);
        assert_eq!(reg.bot_events, vec!["message"]);
        // A person's message reaches both handlers, a bot's only the one that asked.
        let person = Event::Message(json!({"id": 5, "channel": "#genel", "author": "ece", "text": "a", "ts": 1, "bot": false}));
        let bot = Event::Message(json!({"id": 6, "channel": "#genel", "author": "haber", "text": "a", "ts": 1, "bot": true}));
        assert!(run(code, &person, Box::new(rec.clone()), &quick()).unwrap());
        assert!(run(code, &bot, Box::new(rec.clone()), &quick()).unwrap());
        // A bot's private message: the dm handler did not ask for bots.
        let bot_dm = Event::Dm(json!({"id": 7, "channel": "@haber", "author": "haber", "text": "x", "ts": 1, "bot": true}));
        assert!(!run(code, &bot_dm, Box::new(rec.clone()), &quick()).unwrap());
        let dm = Event::Dm(json!({"id": 8, "channel": "@ece", "author": "ece", "text": "selam", "ts": 1, "bot": false}));
        assert!(run(code, &dm, Box::new(rec.clone()), &quick()).unwrap());
        assert_eq!(
            rec.0.lock().unwrap().clone(),
            vec!["send #log kişi ece", "send #log herkes ece false", "send #log herkes haber true", "send @ece aldım: selam"]
        );
        // Options are checked.
        for bad in [
            "magnup.on('join', function() end, {bots = true})",
            "magnup.on('message', function() end, {bots = 1})",
            "magnup.on('message', function() end, {botlar = true})",
            "magnup.on('mesaj', function() end)",
        ] {
            assert!(register(bad, Box::new(Rec::default()), &quick()).is_err(), "{bad}");
        }
    }
}
