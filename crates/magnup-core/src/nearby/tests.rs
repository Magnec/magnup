use super::*;
use magnup_proto::nearby::{public_of, Cert, Item};
use std::sync::mpsc;
use std::time::Duration;

const SERVER: [u8; 32] = [11u8; 32];

fn cert(uid: i64, name: &str, dev: &[u8; 32], server: &[u8; 32]) -> Cert {
    Cert::issue(server, uid, name, &public_of(dev).unwrap(), None, now_ms() + 86_400_000).unwrap()
}

/// An engine with one identity, and the receiving end of its events.
fn node(uid: i64, name: &str, seed: u8, server: &[u8; 32]) -> (Nearby, mpsc::Receiver<Value>) {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let n = Nearby::new(None, move |v| {
        let _ = tx.lock().unwrap().send(v);
    })
    .unwrap();
    let dev = [seed; 32];
    let c = cert(uid, name, &dev, server);
    n.call("identity", &json!({"cert": c, "seed": nb::b64(&dev), "server_name": "Test"})).unwrap();
    (n, rx)
}

fn srv() -> String {
    public_of(&SERVER).unwrap()
}

fn item(uid: i64, seed: u8, ts: i64, ttl: i64) -> Item {
    let dev = [seed; 32];
    Item::sign(&dev, &cert(uid, "x", &dev, &SERVER), ts, ttl, "room", None, r#"{"t":"selam"}"#).unwrap()
}

#[test]
fn store_dedupe_ttl_and_caps() {
    let s = store::Store::open(None).unwrap();
    let now = now_ms();
    let a = item(1, 1, now, 3600);
    assert_eq!(s.add(&a, false, now).unwrap(), store::Added::New);
    assert_eq!(s.add(&a, false, now).unwrap(), store::Added::Known);
    // Expired items leave at the next trim and do not count in the digest.
    let old = item(1, 1, now - 120_000, 60);
    s.add(&old, false, now - 100_000).unwrap();
    assert_eq!(s.ids(&srv(), now).unwrap(), vec![a.id.clone()]);
    s.trim(now).unwrap();
    assert!(!s.has(&old.id).unwrap());
    // One author cannot fill the store: the oldest of theirs goes, an older one is refused.
    for k in 0..store::MAX_PER_AUTHOR {
        s.add(&item(2, 2, now + k, 3600), false, now).unwrap();
    }
    let older = item(2, 2, now - 10, 3600);
    assert_eq!(s.add(&older, false, now).unwrap(), store::Added::Full);
    let newer = item(2, 2, now + 10_000, 3600);
    assert_eq!(s.add(&newer, false, now).unwrap(), store::Added::New);
    let n: i64 = s.list(&srv(), Some("room"), None, 2000).unwrap().iter().filter(|(i, ..)| i.cert.uid == 2).count() as i64;
    assert_eq!(n, store::MAX_PER_AUTHOR);
    // Upload bookkeeping.
    let pend = s.pending(&srv(), 100, now).unwrap();
    assert_eq!(pend.len(), 100);
    s.mark_uploaded(std::slice::from_ref(&a.id)).unwrap();
    assert_eq!(s.stats(now).unwrap().pending, store::MAX_PER_AUTHOR);
    // The digest changes with the content.
    let (d1, n1) = s.digest(&srv(), now).unwrap();
    s.add(&item(3, 3, now, 3600), false, now).unwrap();
    let (d2, n2) = s.digest(&srv(), now).unwrap();
    assert_ne!(d1, d2);
    assert_eq!(n2, n1 + 1);
    assert_eq!(s.clear(false).unwrap() as i64, n2 as i64);
}

/// Items the server keeps failing on (`error`) wait and do not block newer ones; after a
/// number of tries they are given up.
#[test]
fn store_failed_uploads_back_off() {
    let s = store::Store::open(None).unwrap();
    let now = now_ms();
    let old = item(1, 1, now - 1000, 3600);
    let new = item(2, 2, now, 3600);
    s.add(&old, false, now).unwrap();
    s.add(&new, false, now).unwrap();
    let first: Vec<String> = s.pending(&srv(), 1, now).unwrap().into_iter().map(|i| i.id).collect();
    assert_eq!(first, vec![old.id.clone()]);
    s.mark_failed(std::slice::from_ref(&old.id), now).unwrap();
    // The next round gets the newer one; the failed one comes back after a minute.
    let next: Vec<String> = s.pending(&srv(), 1, now).unwrap().into_iter().map(|i| i.id).collect();
    assert_eq!(next, vec![new.id.clone()]);
    assert_eq!(s.pending(&srv(), 10, now + store::FIRST_RETRY_MS).unwrap().len(), 2);
    let st = s.stats(now).unwrap();
    assert_eq!((st.pending, st.retrying, st.failed), (2, 1, 0));
    // The waits grow; after the last try it is given up (still carried, no longer pending).
    let mut t = now;
    for _ in 1..store::MAX_UPLOAD_TRIES {
        t += store::MAX_RETRY_MS;
        assert_eq!(s.pending(&srv(), 10, t).unwrap().iter().filter(|i| i.id == old.id).count(), 1);
        s.mark_failed(std::slice::from_ref(&old.id), t).unwrap();
    }
    assert!(s.pending(&srv(), 10, t + 10 * store::MAX_RETRY_MS).unwrap().iter().all(|i| i.id != old.id));
    let st = s.stats(now).unwrap();
    assert_eq!((st.pending, st.retrying, st.failed), (1, 0, 1));
    assert!(s.has(&old.id).unwrap());
    // Shown as not handed in.
    let listed = s.list(&srv(), Some("room"), None, 10).unwrap();
    assert!(listed.iter().all(|(_, _, up)| !up));
}

#[test]
fn store_add_many_one_transaction() {
    let s = store::Store::open(None).unwrap();
    let now = now_ms();
    let a = item(1, 1, now, 3600);
    let b = item(2, 2, now, 3600);
    s.add(&b, false, now).unwrap();
    let r = s.add_many(&[a.clone(), a.clone(), b.clone()], now).unwrap();
    assert_eq!(r, vec![store::Added::New, store::Added::Known, store::Added::Known]);
    assert_eq!(s.ids(&srv(), now).unwrap().len(), 2);
}

#[test]
fn store_total_cap_keeps_own_items() {
    let s = store::Store::open(None).unwrap();
    let now = now_ms();
    let mine = item(1, 1, now, 3600);
    s.add(&mine, true, now).unwrap();
    // Many authors, each under the per-author cap, more than the store holds.
    let mut uid = 10;
    let mut added = 0;
    while added < store::MAX_ITEMS + 50 {
        for k in 0..50 {
            s.add(&item(uid, (uid % 200) as u8 + 20, now + k, 3600), false, now).unwrap();
        }
        added += 50;
        uid += 1;
    }
    let st = s.stats(now).unwrap();
    assert!(st.items <= store::MAX_ITEMS, "{st:?}");
    assert!(s.has(&mine.id).unwrap(), "own items stay");
}

/// Drives two engines through an in-memory pipe, as the Bluetooth path does.
fn pump(a: &Nearby, ra: &mpsc::Receiver<Value>, b: &Nearby, rb: &mpsc::Receiver<Value>) -> (Vec<Value>, Vec<Value>) {
    let (mut ea, mut eb) = (Vec::new(), Vec::new());
    for _ in 0..50 {
        let mut moved = false;
        while let Ok(v) = ra.try_recv() {
            if v["type"] == "out" {
                let _ = b.call("link.data", &json!({"link": "to-a", "data": v["data"]}));
                moved = true;
            } else {
                ea.push(v);
            }
        }
        while let Ok(v) = rb.try_recv() {
            if v["type"] == "out" {
                let _ = a.call("link.data", &json!({"link": "to-b", "data": v["data"]}));
                moved = true;
            } else {
                eb.push(v);
            }
        }
        if !moved {
            break;
        }
    }
    (ea, eb)
}

#[test]
fn sync_over_a_link_store_and_forward() {
    let (a, ra) = node(1, "Deniz", 1, &SERVER);
    let (b, rb) = node(2, "Ece", 2, &SERVER);
    let (c, rc) = node(3, "Kerem", 3, &SERVER);
    // Deniz writes while alone.
    let s = srv();
    a.call("send", &json!({"srv": s, "kind": "room", "body": r#"{"t":"Su lazım"}"#})).unwrap();
    a.call("send", &json!({"srv": s, "kind": "safe", "body": r#"{"s":"ok"}"#})).unwrap();
    // Deniz meets Ece: both items move, with one hop.
    a.call("link.open", &json!({"link": "to-b", "transport": "bluetooth", "rssi": -60})).unwrap();
    b.call("link.open", &json!({"link": "to-a", "transport": "bluetooth"})).unwrap();
    let (ea, eb) = pump(&a, &ra, &b, &rb);
    let got: Vec<&Value> = eb.iter().filter(|e| e["type"] == "item").collect();
    assert_eq!(got.len(), 2, "{eb:?}");
    assert!(got.iter().all(|e| e["item"]["hops"] == 1 && e["item"]["name"] == "Deniz" && e["via"] == "bluetooth"));
    let peers = ea.iter().rev().find(|e| e["type"] == "peers").unwrap();
    assert_eq!(peers["peers"][0]["users"][0]["name"], "Ece");
    assert_eq!(peers["peers"][0]["rssi"], -60);
    // Ece walks to Kerem (Deniz is gone): Ece carries Deniz's items on.
    a.call("link.close", &json!({"link": "to-b"})).unwrap();
    b.call("link.close", &json!({"link": "to-a"})).unwrap();
    b.call("link.open", &json!({"link": "to-b", "transport": "wifi_direct"})).unwrap();
    c.call("link.open", &json!({"link": "to-a", "transport": "wifi_direct"})).unwrap();
    let (_, ec) = pump(&b, &rb, &c, &rc);
    let got: Vec<&Value> = ec.iter().filter(|e| e["type"] == "item").collect();
    assert_eq!(got.len(), 2);
    assert!(got.iter().all(|e| e["item"]["hops"] == 2));
    // Kerem has internet: the carried items are pending for upload, then marked.
    let pend = c.call("pending", &json!({"srv": s})).unwrap();
    let ids: Vec<Value> = pend["items"].as_array().unwrap().iter().map(|i| i["id"].clone()).collect();
    assert_eq!(ids.len(), 2);
    c.call("uploaded", &json!({"ids": ids})).unwrap();
    assert_eq!(c.call("pending", &json!({"srv": s})).unwrap()["items"].as_array().unwrap().len(), 0);
    // A new item while connected goes at once; one both have is not sent again.
    let (_, ec) = {
        c.call("send", &json!({"srv": s, "kind": "room", "body": r#"{"t":"Buradayım"}"#})).unwrap();
        pump(&b, &rb, &c, &rc)
    };
    assert!(ec.iter().all(|e| e["type"] != "item"));
    let room = b.call("items", &json!({"srv": s, "kind": "room"})).unwrap();
    assert_eq!(room["items"].as_array().unwrap().len(), 2);
}

#[test]
fn strangers_and_forgeries_are_ignored() {
    let (a, ra) = node(1, "Deniz", 1, &SERVER);
    // Same user id and name, but certified by another server key.
    let (x, rx) = node(1, "Deniz", 9, &[99u8; 32]);
    a.call("link.open", &json!({"link": "to-b", "transport": "lan"})).unwrap();
    x.call("link.open", &json!({"link": "to-a", "transport": "lan"})).unwrap();
    let (ea, _) = pump(&a, &ra, &x, &rx);
    assert!(ea.iter().any(|e| e["type"] == "closed"), "{ea:?}");
    assert!(a.call("peers", &json!({})).unwrap()["peers"].as_array().unwrap().is_empty());

    // A member whose items are tampered with on the way.
    let (b, rb) = node(2, "Ece", 2, &SERVER);
    a.call("link.open", &json!({"link": "to-b", "transport": "lan"})).unwrap();
    b.call("link.open", &json!({"link": "to-a", "transport": "lan"})).unwrap();
    pump(&a, &ra, &b, &rb);
    let mut forged = item(2, 2, now_ms(), 3600);
    forged.body = r#"{"t":"sahte"}"#.into();
    let unsigned = {
        let mut i = item(2, 2, now_ms(), 3600);
        i.sig = "x".into();
        i
    };
    let frame = session::encode(&json!({"t": "items", "list": [forged, unsigned]}));
    use base64::Engine;
    a.call("link.data", &json!({"link": "to-b", "data": base64::engine::general_purpose::STANDARD.encode(frame)})).unwrap();
    assert!(ra.try_iter().all(|e| e["type"] != "item"));
    assert!(a.call("items", &json!({"srv": srv()})).unwrap()["items"].as_array().unwrap().is_empty());
}

/// A hostile peer on the link (anyone on the same Wi-Fi can open one): garbage, odd frames
/// and floods of ids must neither panic nor grow what we remember about the link.
#[test]
fn hostile_peer_frames() {
    use base64::Engine;
    let feed = |n: &Nearby, link: &str, bytes: &[u8]| {
        let _ = n.call("link.data", &json!({"link": link, "data": base64::engine::general_purpose::STANDARD.encode(bytes)}));
    };
    let (a, _ra) = node(1, "Deniz", 1, &SERVER);
    // Raw garbage, frames that are not objects, a length past the limit.
    for junk in [&b"\x00\x00\x00\x02[]"[..], b"\xff\xff\xff\xff", b"\x00\x00\x00\x01{", b"\x00\x00\x00\x04null"] {
        a.call("link.open", &json!({"link": "x", "transport": "lan"})).unwrap();
        feed(&a, "x", junk);
        assert!(!a.shared.links.lock().unwrap().contains_key("x"), "{junk:?}");
    }
    // Well-formed frames with wrong types everywhere, before and after hello.
    a.call("link.open", &json!({"link": "y", "transport": "lan"})).unwrap();
    for f in [
        json!({"t": 5}), json!({"t": "items", "list": "x"}), json!({"t": "items", "list": [1, null, {"id": 3}]}),
        json!({"t": "ids", "srv": 1, "ids": [1, 2]}), json!({"t": "inv", "srv": [], "sum": 7}),
        json!({"t": "hello", "node": 5, "certs": "x"}),
    ] {
        feed(&a, "y", &session::encode(&f));
    }
    // Floods of ids from a verified peer that we do not hold must not be remembered.
    let (b, rb) = node(2, "Ece", 2, &SERVER);
    let (a2, ra2) = node(1, "Deniz", 1, &SERVER);
    a2.call("link.open", &json!({"link": "to-b", "transport": "lan"})).unwrap();
    b.call("link.open", &json!({"link": "to-a", "transport": "lan"})).unwrap();
    pump(&a2, &ra2, &b, &rb);
    let own = a2.call("send", &json!({"srv": srv(), "kind": "room", "body": r#"{"t":"selam"}"#})).unwrap();
    let own_id = own["item"]["id"].as_str().unwrap().to_string();
    let link = a2.shared.links.lock().unwrap().get("to-b").cloned().expect("still open");
    link.sess.lock().unwrap().known.clear();
    for k in 0..20 {
        let ids: Vec<String> = (0..session::MAX_IDS).map(|i| format!("{k}-{i}-{}", "a".repeat(40))).collect();
        feed(&a2, "to-b", &session::encode(&json!({"t": "ids", "srv": srv(), "ids": ids})));
    }
    feed(&a2, "to-b", &session::encode(&json!({"t": "ids", "srv": srv(), "ids": [own_id.clone()]})));
    assert!(a2.shared.links.lock().unwrap().contains_key("to-b"), "still open");
    let known: usize = link.sess.lock().unwrap().known.values().map(|k| k.len()).sum();
    assert_eq!(known, 1);
    assert!(link.sess.lock().unwrap().knows(&srv(), &own_id));
}

/// Frames an engine sent on one of its links, from its events.
fn sent_frames(rx: &mpsc::Receiver<Value>, link: &str) -> Vec<Value> {
    use base64::Engine;
    let mut f = session::Framer::default();
    let mut out = Vec::new();
    for e in rx.try_iter() {
        if e["type"] == "out" && e["link"] == link {
            let bytes = base64::engine::general_purpose::STANDARD.decode(e["data"].as_str().unwrap()).unwrap();
            out.extend(f.push(&bytes).unwrap());
        }
    }
    out
}

fn feed_frame(n: &Nearby, link: &str, f: &Value) {
    use base64::Engine;
    let _ = n.call("link.data", &json!({"link": link, "data": base64::engine::general_purpose::STANDARD.encode(session::encode(f))}));
}

fn today_tag() -> String {
    nb::tag(&srv(), nb::day_of(now_ms()))
}

/// Someone on the Wi-Fi copies a member's beacon tag and certificate (both travel in the
/// clear) but has neither the full server id nor the device key: no names reach them and
/// the replayed certificate does not make them a person nearby.
#[test]
fn handshake_needs_proofs_before_names() {
    let (a, ra) = node(1, "Deniz", 1, &SERVER);
    // Our hello carries no names or certificates.
    a.call("link.open", &json!({"link": "z", "transport": "lan"})).unwrap();
    let hello = sent_frames(&ra, "z");
    assert_eq!(hello.len(), 1);
    assert_eq!(hello[0]["t"], "hello");
    assert!(hello[0].get("certs").is_none() && !hello[0].to_string().contains("Deniz"), "{}", hello[0]);
    let our_nonce = hello[0]["nonce"].as_str().unwrap().to_string();
    // An outsider shows the copied tag: we answer with a proof only, then it cannot prove.
    let nonce = nb::b64(&[5u8; 16]);
    feed_frame(&a, "z", &json!({"t": "hello", "v": 2, "node": "evil", "nonce": nonce, "tags": [today_tag()]}));
    let got = sent_frames(&ra, "z");
    assert_eq!(got.iter().map(|f| f["t"].as_str().unwrap()).collect::<Vec<_>>(), vec!["proof"]);
    feed_frame(&a, "z", &json!({"t": "proof", "p": ["bilmiyorum"]}));
    let got = sent_frames(&ra, "z");
    assert!(got.iter().all(|f| f["t"] != "auth"), "{got:?}");
    assert!(!a.shared.links.lock().unwrap().contains_key("z"));

    // Someone who knows the server id (an old member) and replays Ece's certificate: our
    // certificate goes out (they proved the server), but theirs cannot sign the nonces.
    a.call("link.open", &json!({"link": "y", "transport": "lan"})).unwrap();
    let our_nonce = {
        let _ = our_nonce;
        sent_frames(&ra, "y")[0]["nonce"].as_str().unwrap().to_string()
    };
    feed_frame(&a, "y", &json!({"t": "hello", "v": 2, "node": "evil", "nonce": nonce, "tags": [today_tag()]}));
    let a_node = a.shared.node.clone();
    feed_frame(&a, "y", &json!({"t": "proof", "p": [nb::member_proof(&srv(), "evil", &a_node, &our_nonce)]}));
    let got = sent_frames(&ra, "y");
    let auth = got.iter().find(|f| f["t"] == "auth").expect("auth after a valid proof");
    assert_eq!(auth["certs"][0]["name"], "Deniz");
    let ece = cert(2, "Ece", &[2u8; 32], &SERVER);
    let wrong = nb::sign_hello(&[9u8; 32], &srv(), "evil", &a_node, &nonce, &our_nonce).unwrap();
    feed_frame(&a, "y", &json!({"t": "auth", "certs": [ece], "sigs": [wrong]}));
    assert!(!a.shared.links.lock().unwrap().contains_key("y"));
    assert!(a.call("peers", &json!({})).unwrap()["peers"].as_array().unwrap().is_empty());
    // A signature from an earlier connection (other nonces) does not pass either.
    a.call("link.open", &json!({"link": "x", "transport": "lan"})).unwrap();
    let n3 = sent_frames(&ra, "x")[0]["nonce"].as_str().unwrap().to_string();
    feed_frame(&a, "x", &json!({"t": "hello", "v": 2, "node": "evil", "nonce": nonce, "tags": [today_tag()]}));
    feed_frame(&a, "x", &json!({"t": "proof", "p": [nb::member_proof(&srv(), "evil", &a_node, &n3)]}));
    let old = nb::sign_hello(&[2u8; 32], &srv(), "evil", &a_node, &nonce, &our_nonce).unwrap();
    feed_frame(&a, "x", &json!({"t": "auth", "certs": [cert(2, "Ece", &[2u8; 32], &SERVER)], "sigs": [old]}));
    assert!(!a.shared.links.lock().unwrap().contains_key("x"));
    // Version 1 hellos (certificates in the first frame) are refused.
    a.call("link.open", &json!({"link": "w", "transport": "lan"})).unwrap();
    feed_frame(&a, "w", &json!({"t": "hello", "v": 1, "node": "eski", "certs": [cert(2, "Ece", &[2u8; 32], &SERVER)]}));
    assert!(!a.shared.links.lock().unwrap().contains_key("w"));
}

/// Plays the other side of the handshake by hand with a given node id and device key.
fn handshake_as(a: &Nearby, ra: &mpsc::Receiver<Value>, link: &str, node_id: &str, uid: i64, seed: u8) {
    a.call("link.open", &json!({"link": link, "transport": "bluetooth"})).unwrap();
    let a_nonce = sent_frames(ra, link)[0]["nonce"].as_str().unwrap().to_string();
    let a_node = a.shared.node.clone();
    let nonce = nb::b64(&[seed; 16]);
    feed_frame(a, link, &json!({"t": "hello", "v": 2, "node": node_id, "nonce": nonce, "tags": [today_tag()]}));
    feed_frame(a, link, &json!({"t": "proof", "p": [nb::member_proof(&srv(), node_id, &a_node, &a_nonce)]}));
    let sig = nb::sign_hello(&[seed; 32], &srv(), node_id, &a_node, &nonce, &a_nonce).unwrap();
    feed_frame(a, link, &json!({"t": "auth", "certs": [cert(uid, "Kerem", &[seed; 32], &SERVER)], "sigs": [sig]}));
}

/// Another member claims Ece's node id (it is public in her beacon): Ece's link stays.
#[test]
fn claimed_node_id_does_not_drop_the_real_peer() {
    let (a, ra) = node(1, "Deniz", 1, &SERVER);
    let (b, rb) = node(2, "Ece", 2, &SERVER);
    a.call("link.open", &json!({"link": "to-b", "transport": "lan"})).unwrap();
    b.call("link.open", &json!({"link": "to-a", "transport": "lan"})).unwrap();
    pump(&a, &ra, &b, &rb);
    let b_node = b.shared.node.clone();
    handshake_as(&a, &ra, "kerem", &b_node, 3, 3);
    let links = a.shared.links.lock().unwrap().keys().cloned().collect::<std::collections::HashSet<_>>();
    assert!(links.contains("to-b") && links.contains("kerem"), "{links:?}");
    let peers = a.call("peers", &json!({})).unwrap()["peers"].as_array().unwrap().len();
    assert_eq!(peers, 2);
}

/// Drives two engines over several links, each named by its pair.
fn pump_pairs(a: &Nearby, ra: &mpsc::Receiver<Value>, b: &Nearby, rb: &mpsc::Receiver<Value>, pairs: &[(&str, &str)]) {
    for _ in 0..100 {
        let mut moved = false;
        while let Ok(v) = ra.try_recv() {
            if v["type"] == "out" {
                if let Some((_, to)) = pairs.iter().find(|(x, _)| v["link"] == *x) {
                    let _ = b.call("link.data", &json!({"link": to, "data": v["data"]}));
                    moved = true;
                }
            } else if v["type"] == "closed" {
                if let Some((_, to)) = pairs.iter().find(|(x, _)| v["link"] == *x) {
                    let _ = b.call("link.close", &json!({"link": to}));
                }
            }
        }
        while let Ok(v) = rb.try_recv() {
            if v["type"] == "out" {
                if let Some((to, _)) = pairs.iter().find(|(_, y)| v["link"] == *y) {
                    let _ = a.call("link.data", &json!({"link": to, "data": v["data"]}));
                    moved = true;
                }
            } else if v["type"] == "closed" {
                if let Some((to, _)) = pairs.iter().find(|(_, y)| v["link"] == *y) {
                    let _ = a.call("link.close", &json!({"link": to}));
                }
            }
        }
        if !moved {
            break;
        }
    }
}

/// Two connections between the same two devices (Bluetooth and Wi-Fi at once): both ends
/// keep the same one, whatever order they saw them in.
#[test]
fn duplicate_links_both_ends_keep_the_same_one() {
    for round in 0..8 {
        let (a, ra) = node(1, "Deniz", 1, &SERVER);
        let (b, rb) = node(2, "Ece", 2, &SERVER);
        let pairs = [("a1", "b1"), ("a2", "b2")];
        // Opened in different orders on the two sides.
        a.call("link.open", &json!({"link": "a1", "transport": "bluetooth"})).unwrap();
        if round % 2 == 0 {
            b.call("link.open", &json!({"link": "b2", "transport": "lan"})).unwrap();
            b.call("link.open", &json!({"link": "b1", "transport": "bluetooth"})).unwrap();
        } else {
            b.call("link.open", &json!({"link": "b1", "transport": "bluetooth"})).unwrap();
            b.call("link.open", &json!({"link": "b2", "transport": "lan"})).unwrap();
        }
        a.call("link.open", &json!({"link": "a2", "transport": "lan"})).unwrap();
        pump_pairs(&a, &ra, &b, &rb, &pairs);
        let la: Vec<String> = a.shared.links.lock().unwrap().keys().cloned().collect();
        let lb: Vec<String> = b.shared.links.lock().unwrap().keys().cloned().collect();
        assert_eq!((la.len(), lb.len()), (1, 1), "{la:?} {lb:?}");
        let partner = pairs.iter().find(|(x, _)| *x == la[0]).unwrap().1;
        assert_eq!(lb[0], partner, "round {round}");
    }
}

#[test]
fn send_needs_identity_and_valid_cert() {
    let (a, _ra) = node(1, "Deniz", 1, &SERVER);
    assert!(a.call("send", &json!({"srv": "nope", "kind": "room", "body": "{}"})).is_err());
    // A key the certificate does not name is refused at registration.
    let c = cert(1, "Deniz", &[1u8; 32], &SERVER);
    assert!(a.call("identity", &json!({"cert": c, "seed": nb::b64(&[2u8; 32])})).is_err());
    // An expired certificate: the app is told to get online once.
    let mut old = Cert::issue(&SERVER, 1, "Deniz", &public_of(&[1u8; 32]).unwrap(), None, now_ms() - 1).unwrap();
    old.exp = now_ms() - 1;
    let old = Cert::issue(&SERVER, 1, "Deniz", &old.key, None, old.exp).unwrap();
    a.call("identity", &json!({"cert": old, "seed": nb::b64(&[1u8; 32])})).unwrap();
    assert_eq!(a.call("send", &json!({"srv": srv(), "kind": "room", "body": "{}"})).unwrap_err(), "cert_expired");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lan_two_peers_in_process() {
    let (a, ra) = node(1, "Deniz", 1, &SERVER);
    let (b, rb) = node(2, "Ece", 2, &SERVER);
    let s = srv();
    a.call("send", &json!({"srv": s, "kind": "room", "body": r#"{"t":"Aynı ağdayız"}"#})).unwrap();
    // Free UDP ports for the two beacons; each sends to the other's.
    let pa = std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let pb = std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let la = a
        .call("start", &json!({"port": 0, "discovery_port": pa, "broadcast": false, "interval_ms": 500, "targets": [format!("127.0.0.1:{pb}")]}))
        .unwrap();
    b.call("start", &json!({"port": 0, "discovery_port": pb, "broadcast": false, "interval_ms": 500, "targets": [format!("127.0.0.1:{pa}")]})).unwrap();
    assert_ne!(la["port"], 0);
    let got = tokio::task::spawn_blocking(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(15);
        while std::time::Instant::now() < deadline {
            if let Ok(v) = rb.recv_timeout(Duration::from_millis(200)) {
                if v["type"] == "item" {
                    return Some(v);
                }
            }
        }
        None
    })
    .await
    .unwrap()
    .expect("item over the LAN");
    assert_eq!(got["item"]["name"], "Deniz");
    assert_eq!(got["via"], "lan");
    // Live: a new item from Ece reaches Deniz over the open connection.
    b.call("send", &json!({"srv": s, "kind": "room", "body": r#"{"t":"Geldi"}"#})).unwrap();
    let got = tokio::task::spawn_blocking(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while std::time::Instant::now() < deadline {
            if let Ok(v) = ra.recv_timeout(Duration::from_millis(200)) {
                if v["type"] == "item" {
                    return Some(v);
                }
            }
        }
        None
    })
    .await
    .unwrap()
    .expect("live item");
    assert_eq!(got["item"]["name"], "Ece");
    assert_eq!(a.call("peers", &json!({})).unwrap()["peers"].as_array().unwrap().len(), 1);
    a.call("stop", &json!({})).unwrap();
    b.call("stop", &json!({})).unwrap();
}
