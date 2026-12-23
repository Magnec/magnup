//! Tests of the JSON command interface the Flutter app uses, against the fake IRC server.
//! `sample_events_json` also writes example JSON to `target/ffi-samples.json` so the Dart
//! parsing code can be checked against real output.

#[path = "../../magnup-irc/tests/common/mod.rs"]
mod common;

use std::time::{Duration, Instant};

use common::MockServer;
use magnup_ffi::Core;
use serde_json::{json, Value};

fn call(core: &Core, v: Value) -> Value {
    let r = core.call(&v.to_string());
    assert_eq!(r["ok"], true, "command {v} failed: {r}");
    r
}

/// Polls until an event matches. Every event is appended to `seen`; `cursor` remembers
/// how far previous waits have looked, so events from the same batch are not lost.
fn wait(core: &Core, seen: &mut Vec<Value>, cursor: &mut usize, what: &str, pred: impl Fn(&Value) -> bool) -> Value {
    let start = Instant::now();
    loop {
        while *cursor < seen.len() {
            let e = seen[*cursor].clone();
            *cursor += 1;
            if pred(&e) {
                return e;
            }
        }
        seen.extend(core.poll().as_array().unwrap().iter().cloned());
        if *cursor == seen.len() {
            assert!(start.elapsed() < Duration::from_secs(8), "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

fn irc_config(server: &MockServer, nick: &str) -> Value {
    json!({
        "host": "127.0.0.1", "port": server.addr.port(), "tls": false, "tls_insecure": false,
        "nick": nick, "alt_nicks": [format!("{nick}_")], "username": "test", "realname": "Magnup",
        "sasl": null, "autojoin": ["#genel"], "encoding": "Utf8"
    })
}

#[test]
fn json_interface_end_to_end() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let server = rt.block_on(MockServer::start(false));
    let dir = std::env::temp_dir().join(format!("magnup-ffi-{}", std::process::id()));
    let core = Core::new(Some(dir.clone())).unwrap();
    let mut seen = Vec::new();
    let mut cur = 0;

    assert_eq!(
        call(&core, json!({"cmd": "version"}))["version"],
        env!("CARGO_PKG_VERSION")
    );
    let bad = core.call("{\"cmd\":\"nope\"}");
    assert_eq!(bad["ok"], false);

    let id = call(
        &core,
        json!({"cmd": "add_irc_account", "name": "Test Ağı", "config": irc_config(&server, "MaviS")}),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    let accounts = call(&core, json!({"cmd": "list_accounts"}))["accounts"].clone();
    assert_eq!(accounts[0]["name"], "Test Ağı");
    assert_eq!(accounts[0]["kind"]["type"], "Irc");
    assert_eq!(accounts[0]["kind"]["config"]["nick"], "MaviS");
    assert!(dir.join("accounts.json").exists());

    call(&core, json!({"cmd": "connect", "id": id}));
    wait(&core, &mut seen, &mut cur, "connected", |e| {
        e["kind"]["source"] == "Status" && e["kind"]["status"] == "Connected"
    });
    wait(&core, &mut seen, &mut cur, "joined", |e| {
        e["kind"]["type"] == "Join" && e["kind"]["is_self"] == true
    });
    wait(&core, &mut seen, &mut cur, "members", |e| {
        e["kind"]["type"] == "Members"
    });

    call(
        &core,
        json!({"cmd": "input", "id": id, "buffer": "#genel", "line": "\u{2}Selam\u{2} herkese"}),
    );
    let msg = wait(&core, &mut seen, &mut cur, "echo", |e| e["kind"]["type"] == "Message");
    assert_eq!(msg["account"], id.as_str());
    assert_eq!(msg["kind"]["buffer"], "#genel");
    assert_eq!(msg["kind"]["is_self"], true);
    assert_eq!(msg["kind"]["spans"][0]["text"], "Selam");
    assert_eq!(msg["kind"]["spans"][0]["style"]["bold"], true);

    call(
        &core,
        json!({"cmd": "input", "id": id, "buffer": "", "line": "/bilinmeyen"}),
    );
    wait(&core, &mut seen, &mut cur, "notice", |e| {
        e["kind"]["source"] == "Notice"
    });

    let st = call(&core, json!({"cmd": "state", "id": id}))["state"].clone();
    assert_eq!(st["me"], "MaviS");
    assert_eq!(st["channels"][0]["name"], "#genel");
    assert_eq!(st["channels"][0]["members"][0]["role"], "Aop");

    let spans = call(&core, json!({"cmd": "format", "text": "\u{3}04,01kırmızı"}))["spans"].clone();
    assert_eq!(spans[0]["style"]["fg"], json!({"Palette": 4}));

    call(&core, json!({"cmd": "disconnect", "id": id}));
    wait(&core, &mut seen, &mut cur, "disconnected", |e| {
        e["kind"]["status"] == "Disconnected"
    });

    // Wipe removes the account list from memory and disk.
    call(&core, json!({"cmd": "wipe"}));
    assert_eq!(call(&core, json!({"cmd": "list_accounts"}))["accounts"], json!([]));
    assert!(!dir.join("accounts.json").exists());

    // Keep one example of each event type for the Dart side.
    let mut samples: Vec<Value> = Vec::new();
    for e in seen {
        let key = format!("{}:{}{}", e["kind"]["source"], e["kind"]["type"], e["kind"]["status"]);
        if !samples
            .iter()
            .any(|s| format!("{}:{}{}", s["kind"]["source"], s["kind"]["type"], s["kind"]["status"]) == key)
        {
            samples.push(e);
        }
    }
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ffi-samples.json");
    std::fs::write(out, serde_json::to_string_pretty(&samples).unwrap()).unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn c_functions_roundtrip() {
    use std::ffi::{CStr, CString};
    unsafe {
        assert_eq!(magnup_ffi::magnup_init(std::ptr::null()), 0);
        assert_eq!(magnup_ffi::magnup_init(std::ptr::null()), 1);
        let req = CString::new(r#"{"cmd":"version"}"#).unwrap();
        let p = magnup_ffi::magnup_call(req.as_ptr());
        let reply: Value = serde_json::from_str(CStr::from_ptr(p).to_str().unwrap()).unwrap();
        magnup_ffi::magnup_free(p);
        assert_eq!(reply["ok"], true);
        let p = magnup_ffi::magnup_poll();
        assert_eq!(CStr::from_ptr(p).to_str().unwrap(), "[]");
        magnup_ffi::magnup_free(p);
    }
}

#[test]
fn client_certificate_commands() {
    let core = Core::new(None).unwrap();
    let made = call(&core, json!({"cmd": "generate_client_cert", "name": "Kedi"}));
    let (cert, key) = (made["cert"].as_str().unwrap(), made["key"].as_str().unwrap());
    assert!(cert.contains("BEGIN CERTIFICATE") && key.contains("BEGIN PRIVATE KEY"));
    assert_eq!(made["sha256"].as_str().unwrap().len(), 64);
    assert_eq!(made["sha512"].as_str().unwrap().len(), 128);

    let fp = call(&core, json!({"cmd": "client_cert_fingerprints", "cert": cert}));
    assert_eq!(fp["sha256"], made["sha256"]);

    // One combined .pem file, as irssi and WeeChat use.
    let imported = call(&core, json!({"cmd": "import_client_cert", "cert": format!("{cert}{key}")}));
    assert_eq!(imported["sha256"], made["sha256"]);
    assert_eq!(imported["key"], made["key"]);

    let missing = core.call(&json!({"cmd": "import_client_cert", "cert": cert}).to_string());
    assert_eq!(missing["ok"], false);
    assert!(missing["error"].as_str().unwrap().contains("özel anahtar bulunamadı"));

    // The certificate (not the key) is kept in the account file.
    let mut cfg = json!({
        "host": "irc.example.net", "port": 6697, "tls": true, "nick": "Kedi", "username": "kedi",
        "realname": "Magnup", "sasl": {"account": "", "mechanism": "External"}, "client_cert": cert
    });
    let id = call(&core, json!({"cmd": "add_irc_account", "name": "Örnek", "config": cfg.take(), "autoconnect": false}))["id"].clone();
    let list = call(&core, json!({"cmd": "list_accounts"}));
    let acc = list["accounts"].as_array().unwrap().iter().find(|a| a["id"] == id).unwrap();
    assert_eq!(acc["kind"]["config"]["client_cert"], cert);
    assert_eq!(acc["kind"]["config"]["sasl"]["mechanism"], "External");
    assert!(!list.to_string().contains("PRIVATE KEY"));
}

/// Yakındakiler through the JSON interface: an identity, a message, events with
/// `source: "Nearby"`, and the bytes for an Android link as `out` events.
#[test]
fn nearby_commands() {
    let dir = tempfile_dir();
    let core = Core::new(Some(dir.clone())).unwrap();
    let server = [5u8; 32];
    let dev = [6u8; 32];
    let key = magnup_proto_key(&dev);
    let cert = magnup_core_cert(&server, &key);
    let seed = b64url(&dev);
    let r = call(&core, json!({"cmd": "nearby", "op": "identity", "p": {"cert": cert, "seed": seed, "server_name": "Test"}}));
    let srv = r["srv"].as_str().unwrap().to_string();
    let r = call(&core, json!({"cmd": "nearby", "op": "send", "p": {"srv": srv, "kind": "room", "body": "{\"t\":\"Merhaba\"}"}}));
    assert_eq!(r["item"]["name"], "Deniz");
    let st = call(&core, json!({"cmd": "nearby", "op": "stats"}));
    assert_eq!(st["stats"]["own"], 1);
    call(&core, json!({"cmd": "nearby", "op": "link.open", "p": {"link": "bt-1", "transport": "bluetooth"}}));
    let ev = core.poll();
    let out = ev.as_array().unwrap().iter().find(|e| e["source"] == "Nearby" && e["type"] == "out").expect("hello for the link");
    assert_eq!(out["link"], "bt-1");
    let bad = core.call(&json!({"cmd": "nearby", "op": "nonsense"}).to_string());
    assert_eq!(bad["ok"], false);
    assert!(dir.join("nearby.db").exists());
    let _ = std::fs::remove_dir_all(dir);
}

fn tempfile_dir() -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("magnup-ffi-nearby-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn b64url(b: &[u8]) -> String {
    magnup_proto::nearby::b64(b)
}

fn magnup_proto_key(seed: &[u8]) -> String {
    magnup_proto::nearby::public_of(seed).unwrap()
}

fn magnup_core_cert(server: &[u8], key: &str) -> Value {
    let exp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64 + 86_400_000;
    serde_json::to_value(magnup_proto::nearby::Cert::issue(server, 1, "Deniz", key, None, exp).unwrap()).unwrap()
}
