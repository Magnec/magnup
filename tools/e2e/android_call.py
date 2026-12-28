#!/usr/bin/env python3
"""Android call test: the real Android app (emulator or phone over adb) calls, and is
called by, a headless Chrome through a local magnupd; sound must go both ways.

    python3 tools/e2e/android_call.py --apk app.apk [--magnupd target/debug/magnupd]
        [--cases in:telecom,in:plain,out:telecom,out:plain] [--secs 15] [--out dir]

The APK is the app built with app/integration_test/android_call_e2e.dart as its entry
point (see that file). This script serves its settings on --ctrl-port (the emulator reaches
the host as 10.0.2.2), and for each case:

  1. new accounts (droidN, webN), the app's data cleared, permissions granted, app started;
  2. the app logs in; Chrome logs in;
  3. `in`: Chrome calls the phone and the app answers; `out`: the app calls Chrome;
  4. both sides report getStats every second; the case passes when, over the window,
     - the phone's microphone line sends packets (outbound-rtp packetsSent grows),
     - Chrome receives and plays them (packetsReceived and totalSamplesReceived grow),
     - the phone receives and plays Chrome's audio with energy in it (Chrome's fake
       microphone is a tone/speech signal),
     - Chrome's own microphone line sends.

After the mode, a case may say what kind of phone it is (5.3.1): `ask` — just installed, no
permission given yet, the person allows the microphone when Android asks; `slow` — they take
15 seconds over it; `deny` — they refuse, then
allow it in the settings and answer again; `home` — once talking, they leave the app, and
Android must not silence the microphone (`dumpsys`: the service's type, the recorder).

`telecom` / `plain`: Android's call system integration on or off (Settings → Phone).
Exit status 0 when every case passes. Details: docs/SES-SORUNU-4-2-3.md (Turkish).
"""
import argparse
import json
import os
import socket
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import run as e2e  # noqa: E402

PKG = "com.magnup.app"


def host_ip():
    """The host's address on its network: reachable from Chrome and, through the
    emulator's NAT, from the phone (as a server's public address is in production)."""
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    try:
        s.connect(("8.8.8.8", 80))
        return s.getsockname()[0]
    except OSError:
        return "127.0.0.1"
    finally:
        s.close()


class Ctrl:
    """What the app fetches and reports (app/integration_test/android_call_e2e.dart)."""

    def __init__(self, port):
        self.config = {}
        self.ready = threading.Event()
        self.done = threading.Event()
        self.result = None
        self.samples = []
        self.logs = []
        ctrl = self

        class H(BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def _json(self, obj):
                body = json.dumps(obj).encode()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def do_GET(self):
                self._json(ctrl.config if self.path == "/config" else {})

            def do_POST(self):
                n = int(self.headers.get("Content-Length") or 0)
                data = json.loads(self.rfile.read(n) or b"{}")
                if self.path == "/log":
                    msg = data.get("msg", "")
                    ctrl.logs.append(msg)
                    print(f"    [app] {msg}", flush=True)
                elif self.path == "/ready":
                    ctrl.ready.set()
                elif self.path == "/sample":
                    ctrl.samples.append(data)
                elif self.path == "/result":
                    ctrl.result = data
                    ctrl.done.set()
                self._json({})

        self.http = ThreadingHTTPServer(("0.0.0.0", port), H)
        threading.Thread(target=self.http.serve_forever, daemon=True).start()

    def reset(self, config):
        self.config = config
        self.ready.clear()
        self.done.clear()
        self.result = None
        self.samples = []
        self.logs = []


def adb(*args, check=True, timeout=60):
    r = subprocess.run(["adb", *args], capture_output=True, text=True, timeout=timeout)
    if check and r.returncode != 0:
        raise RuntimeError(f"adb {' '.join(args)}: {r.stdout}{r.stderr}")
    return r.stdout


def tap_text(words, timeout=30):
    """Taps the first thing on screen whose text says one of `words` (the call
    notification's Answer button). Returns what was tapped, or None."""
    import re

    end = time.time() + timeout
    expanded = False
    while time.time() < end:
        adb("shell", "uiautomator", "dump", "/sdcard/ui.xml", check=False, timeout=30)
        xml = adb("shell", "cat", "/sdcard/ui.xml", check=False)
        for node in re.findall(r"<node [^>]*>", xml):
            attrs = dict(re.findall(r'([\w-]+)="([^"]*)"', node))
            label = next((attrs.get(k, "").strip() for k in ("text", "content-desc") if attrs.get(k, "").strip().lower() in words), None)
            b = re.match(r"\[(\d+),(\d+)\]\[(\d+),(\d+)\]", attrs.get("bounds", ""))
            if label and b:
                x1, y1, x2, y2 = map(int, b.groups())
                adb("shell", "input", "tap", str((x1 + x2) // 2), str((y1 + y2) // 2))
                return label
        if not expanded and time.time() > end - timeout + 6:
            adb("shell", "cmd", "statusbar", "expand-notifications", check=False)
            expanded = True
        time.sleep(1)
    return None


class Asked:
    """Answers Android's permission windows as a person would, one after another."""

    ALLOW = {"while using the app", "allow", "only this time"}
    DENY = {"don’t allow", "don't allow"}

    def __init__(self, deny=False, wait=0):
        self.words, self.wait, self.tapped, self.on = (self.DENY if deny else self.ALLOW), wait, [], True
        threading.Thread(target=self.run, daemon=True).start()

    def run(self):
        import re

        while self.on:
            try:
                adb("shell", "uiautomator", "dump", "/sdcard/perm.xml", check=False, timeout=30)
                xml = adb("shell", "cat", "/sdcard/perm.xml", check=False)
            except Exception:  # noqa: BLE001
                continue
            if "permissioncontroller" not in xml:
                time.sleep(0.5)
                continue
            nodes = [dict(re.findall(r'([\w:-]+)="([^"]*)"', n)) for n in re.findall(r"<node [^>]*>", xml)]
            what = next((n.get("text", "") for n in nodes if "permission_message" in n.get("resource-id", "")), "?")
            if self.wait and "record audio" in what.lower():
                time.sleep(self.wait)
                self.wait = 0
            for n in nodes:
                b = re.match(r"\[(\d+),(\d+)\]\[(\d+),(\d+)\]", n.get("bounds", ""))
                if b and n.get("text", "").strip().lower() in self.words:
                    x1, y1, x2, y2 = map(int, b.groups())
                    adb("shell", "input", "tap", str((x1 + x2) // 2), str((y1 + y2) // 2))
                    self.tapped.append((what, n["text"]))
                    print(f"    [permission] {what!r} -> {n['text']!r}", flush=True)
                    break
            time.sleep(1)


def mic_state():
    """What Android says about our recording and our foreground service."""
    import re

    svc = adb("shell", "dumpsys", "activity", "services", PKG, check=False)
    rec = adb("shell", "dumpsys", "audio", check=False)
    lines = [x.strip() for x in rec.splitlines() if PKG in x and ("source" in x or "silenced" in x)]
    types = re.findall(r"foregroundServiceType=0x([0-9a-f]+)|types=(?:0x)?([0-9a-fA-F]+)", svc)
    bits = [int(a or b, 16) for a, b in types]
    return {"service_types": [hex(b) for b in bits], "microphone_type": any(b & 0x80 for b in bits), "recording": lines[-6:],
            "service_lines": [x.strip() for x in svc.splitlines() if "oreground" in x][:8]}


def grow(rows, get):
    """How much a counter grew over the rows (None: never reported)."""
    vals = [get(r) for r in rows]
    vals = [v for v in vals if isinstance(v, (int, float))]
    if not vals:
        return None
    return vals[-1] - vals[0]


def check_case(app_samples, chrome_rows, droid, web, last=None):
    """The verdict of one case: (passed, details). `last`: judge only the last seconds
    (after something was done to the call)."""
    d = {}
    s = app_samples[2:] if len(app_samples) > 4 else app_samples  # the first seconds settle
    if last:
        s = app_samples[-last:]
        chrome_rows = chrome_rows[-last:]

    def mic(r):
        outs = r.get("out") or {}
        # The microphone line is the first audio line the app adds (mid 0).
        x = outs.get("0") or (next(iter(outs.values())) if outs else None)
        return x

    d["phone_mic_packets"] = grow(s, lambda r: (mic(r) or {}).get("packetsSent"))
    d["phone_mic_energy"] = grow(s, lambda r: (mic(r) or {}).get("energy"))
    d["phone_mic_captured_s"] = grow(s, lambda r: (mic(r) or {}).get("captured"))
    d["phone_mic_codec"] = (mic(s[-1]) or {}).get("codec") if s else None

    def inbound(r, k):
        return sum((x.get(k) or 0) for x in (r.get("in") or {}).values()) if r.get("in") else None

    d["phone_in_packets"] = grow(s, lambda r: inbound(r, "packetsReceived"))
    d["phone_in_samples"] = grow(s, lambda r: inbound(r, "totalSamplesReceived"))
    d["phone_in_energy"] = grow(s, lambda r: inbound(r, "energy"))
    d["phone_in_codecs"] = sorted({x.get("codec") for x in (s[-1].get("in") or {}).values()}) if s else []
    d["phone_mic_problem"] = sorted({r.get("mic_problem") for r in app_samples if r.get("mic_problem")})
    d["phone_pair"] = s[-1].get("pair") if s else None
    d["phone_audio_restarts"] = max([r.get("audio_restarts") or 0 for r in app_samples] or [0])
    key = f"{droid}|audio"
    rows = chrome_rows[2:] if len(chrome_rows) > 4 else chrome_rows
    d["chrome_in"] = e2e.audio_metrics(rows, key)
    d["chrome_in_energy"] = grow(rows, lambda r: (r["in"].get(key) or {}).get("totalAudioEnergy"))
    d["chrome_out_packets"] = grow(rows, lambda r: sum((v.get("packetsSent") or 0) for k, v in r["out"].items() if k.startswith("audio:")))
    problems = []
    # A silent microphone (an emulator without sound) sends only DTX packets (every
    # 400 ms): packets must leave, and the audio device must deliver frames all along.
    span = (s[-1]["t"] - s[0]["t"]) if len(s) > 1 else 0
    if not d["phone_mic_packets"] or d["phone_mic_packets"] < max(5, span * 1.5):
        problems.append("the phone's microphone sends no packets")
    cap = d["phone_mic_captured_s"]
    if cap is not None and span and cap < span * 0.8:
        problems.append(f"the phone's audio device delivered {cap:.1f} s of microphone audio in {span:.1f} s")
    ci = d["chrome_in"]
    if "error" in ci or not ci.get("playing"):
        problems.append("Chrome receives/plays nothing from the phone")
    if not d["phone_in_packets"] or d["phone_in_packets"] < 100:
        problems.append("the phone receives no audio packets")
    if not d["phone_in_samples"]:
        problems.append("the phone plays no samples")
    if not d["phone_in_energy"]:
        problems.append("the phone hears only silence")
    if not d["chrome_out_packets"]:
        problems.append("Chrome's microphone sends nothing")
    d["problems"] = problems
    return not problems, d


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--apk", required=True)
    ap.add_argument("--magnupd", default=None)
    ap.add_argument("--chrome", default="/usr/bin/google-chrome")
    ap.add_argument("--cases", default="in:telecom,in:plain,out:telecom,out:plain,inbg:telecom,inbg:plain,in:plain:kill,out:telecom:kill,in:plain:ask,out:telecom:ask,inbg:plain:ask,in:telecom:ask:home,in:plain:slow,in:plain:deny")
    ap.add_argument("--secs", type=int, default=15)
    ap.add_argument("--ctrl-port", type=int, default=8799)
    ap.add_argument("--out", default=None)
    ap.add_argument("--public-ip", default=None, help="the server's media address (default: this host's network address)")
    ap.add_argument("--no-install", action="store_true")
    ap.add_argument("--phone-host", default="10.0.2.2", help="this host as the phone reaches it (emulator: 10.0.2.2; a real phone: this computer's address)")
    args = ap.parse_args()

    magnupd = args.magnupd
    if not magnupd:
        tgt = os.environ.get("CARGO_TARGET_DIR") or str(e2e.ROOT / "target")
        magnupd = str(Path(tgt) / "debug" / "magnupd")
    out = Path(args.out or tempfile.mkdtemp(prefix="android-e2e-"))
    out.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix="android-e2e-srv-"))
    ip = args.public_ip or host_ip()
    print(f"==> server media address {ip}, output {out}", flush=True)
    server = e2e.Server(magnupd, None, work, extra_env={"E2E_RUST_LOG": "info"}, public_ip=ip)
    port = server.http
    ctrl = Ctrl(args.ctrl_port)
    # Root (emulator images with Google APIs allow it): needed to kill the audio server.
    adb("root", check=False)
    time.sleep(3)
    adb("wait-for-device", check=False, timeout=60)
    feats = adb("shell", "pm", "list", "features", check=False)
    print("    telecom feature:", "android.software.connectionservice" in feats, "android.software.telecom" in feats, flush=True)
    if not args.no_install:
        print("==> installing", flush=True)
        adb("install", "-r", "-g", args.apk, timeout=300)
        perms = adb("shell", "dumpsys", "package", PKG, check=False)
        print("    MANAGE_OWN_CALLS granted:", "android.permission.MANAGE_OWN_CALLS: granted=true" in perms, flush=True)
    speech = work / "speech.wav"
    subprocess.run([sys.executable, str(HERE / "speech.py"), str(speech), "60"], check=True)
    browser = e2e.Browser(args.chrome, str(speech))
    results = {}
    try:
        for n, case in enumerate(args.cases.split(","), 1):
            direction, mode, *extra = case.split(":")
            kill = "kill" in extra
            fresh = bool({"ask", "slow", "deny"} & set(extra))
            asked = None
            droid, web = f"droid{n}", f"web{n}"
            toks = server.accounts([droid, web])
            print(f"==> case {case}: {droid} (phone) <-> {web} (Chrome)", flush=True)
            ctrl.reset({
                "server": f"http://{args.phone_host}:{port}",
                "user": droid,
                "password": "parola123",
                "peer": web,
                "direction": direction,
                "telecom": mode == "telecom",
                "secs": args.secs + (15 if kill or "home" in extra else 0) + (25 if fresh else 0),
            })
            adb("shell", "am", "force-stop", PKG)
            adb("shell", "pm", "clear", PKG)
            for perm in ("RECORD_AUDIO", "CAMERA", "POST_NOTIFICATIONS", "BLUETOOTH_CONNECT", "READ_PHONE_STATE"):
                adb("shell", "pm", "revoke" if fresh else "grant", PKG, f"android.permission.{perm}", check=False)
            if fresh:
                asked = Asked(deny="deny" in extra, wait=15 if "slow" in extra else 0)
            adb("logcat", "-c", check=False)
            adb("shell", "am", "start", "-W", "-n", f"{PKG}/.MainActivity", timeout=120)
            c = e2e.Client(browser, server, web, toks[web])
            res = {}
            try:
                if not ctrl.ready.wait(180):
                    raise RuntimeError("the app did not log in")
                if direction == "inbg":
                    # The app goes to the background; the call rings with its notification
                    # and Answer is tapped there (the owner's case in 4.2.1/4.2.2).
                    adb("shell", "input", "keyevent", "KEYCODE_HOME")
                    time.sleep(3)
                    r = c.ok("call.start", {"user": droid, "video": False})
                    c.join(r["room"])
                    res_tap = tap_text({"answer", "yanıtla", "cevapla"})
                    print(f"    tapped: {res_tap}", flush=True)
                    if not res_tap:
                        adb("shell", "screencap", "-p", "/sdcard/s.png", check=False)
                        subprocess.run(["adb", "pull", "/sdcard/s.png", str(out / f"{case.replace(':', '-')}-noanswer.png")], capture_output=True)
                elif direction == "in":
                    r = c.ok("call.start", {"user": droid, "video": False})
                    c.join(r["room"])
                else:
                    ev = c.wait_event("call.ringing", 60000)
                    c.ok("call.accept", {"id": ev["id"]})
                    c.join(ev["room"])
                c.take_stats()
                if "deny" in extra:
                    end = time.time() + 60
                    while not any("mic refused" in x for x in ctrl.logs) and time.time() < end:
                        time.sleep(0.5)
                    time.sleep(3)
                    asked.on = False
                    adb("shell", "pm", "grant", PKG, "android.permission.RECORD_AUDIO")
                if kill:
                    # The phone's audio server dies and comes back (what a route or mode
                    # change does to a low-latency stream on some phones): every AudioTrack
                    # and AudioRecord of the app is dead. The call must recover by itself.
                    end = time.time() + 120
                    while not any("voice connected" in x for x in ctrl.logs) and time.time() < end:
                        time.sleep(0.5)
                    time.sleep(5)
                    print("    killing audioserver", flush=True)
                    print("    " + adb("shell", "pidof audioserver; kill $(pidof audioserver); sleep 1; pidof audioserver", check=False).strip(), flush=True)
                states = []
                if fresh or "home" in extra:
                    end = time.time() + 90
                    while not any("voice connected" in x for x in ctrl.logs) and not ctrl.done.is_set() and time.time() < end:
                        time.sleep(0.5)
                    time.sleep(22 if "slow" in extra else 10)
                    states.append(mic_state())
                    subprocess.run(f"adb exec-out screencap -p > {out / (case.replace(':', '-') + '.png')}", shell=True)
                    if "home" in extra:
                        adb("shell", "input", "keyevent", "KEYCODE_HOME")
                        time.sleep(10)
                        states.append(mic_state())
                    for x in states:
                        print("    " + json.dumps(x), flush=True)
                if not ctrl.done.wait(args.secs + 120):
                    raise RuntimeError("the app reported no result")
                rows = c.take_stats()
                if ctrl.result.get("error"):
                    raise RuntimeError("app: " + ctrl.result["error"])
                ok, res = check_case(ctrl.result.get("samples") or [], rows, droid, web, last=10 if kill or fresh or "home" in extra else None)
                res["states"] = states
                if states:
                    if not states[-1]["microphone_type"]:
                        res["problems"].append("the call's service is not a microphone service")
                    if any("silenced:true" in x or "silenced=true" in x for x in states[-1]["recording"]):
                        res["problems"].append("Android silences the microphone")
                    ok = not res["problems"]
                res["ok"] = ok
                (out / f"{case.replace(':', '-')}-chrome.json").write_text(json.dumps(rows, indent=1))
            except Exception as e:  # noqa: BLE001
                res = {"ok": False, "error": str(e)}
                try:
                    res["chrome_logs"] = c.logs()[-40:]
                except Exception:
                    pass
            if asked:
                asked.on = False
                res["asked"] = asked.tapped
            res["app_logs"] = ctrl.logs[-40:]
            (out / f"{case.replace(':', '-')}-app.json").write_text(json.dumps({"samples": ctrl.samples, "result": ctrl.result}, indent=1))
            (out / f"{case.replace(':', '-')}-logcat.txt").write_text(adb("logcat", "-d", "-v", "time", check=False, timeout=120))
            c.leave()
            e2e.Ctx.close_pages(type("X", (), {"browser": browser, "relays": []})())
            results[case] = res
            print(f"    {'PASS' if res.get('ok') else 'FAIL'} {json.dumps(res, default=str)[:3000]}", flush=True)
            adb("shell", "am", "force-stop", PKG, check=False)
            time.sleep(2)
    finally:
        browser.close()
        server.stop()
        ctrl.http.shutdown()
        try:
            import shutil

            shutil.copy(work / "magnupd.log", out / "magnupd.log")
        except Exception:
            pass
    (out / "results.json").write_text(json.dumps(results, indent=1, default=str))
    bad = [k for k, v in results.items() if not v.get("ok")]
    print("==> " + ("all cases passed" if not bad else "FAILED: " + ", ".join(bad)), flush=True)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
