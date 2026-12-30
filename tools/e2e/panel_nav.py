#!/usr/bin/env python3
"""The admin panel's frame (5.4): every section and tab opens without an error and without
sideways scrolling (desktop and phone width, light and dark, Turkish and English), the
links of the overview's "needs your attention" lead to a page, and the search (Ctrl+K)
works by keyboard.

    python3 tools/e2e/panel_nav.py --magnupd target/debug/magnupd --web app/build/web [--shots DIR]
"""

import argparse
import subprocess
import sys
import tempfile
from pathlib import Path

from playwright.sync_api import sync_playwright

from run import Server

CONTRAST = """() => {
  const rgb = s => (s.match(/[\\d.]+/g) || []).map(Number);
  const lum = c => { const f = c.slice(0, 3).map(v => { v /= 255; return v <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4; }); return .2126 * f[0] + .7152 * f[1] + .0722 * f[2]; };
  const over = (a, b) => { const k = a[3] ?? 1; return [0, 1, 2].map(i => a[i] * k + b[i] * (1 - k)); };
  const back = e => { const st = []; for (; e; e = e.parentElement) { const s = getComputedStyle(e); if (s.backgroundImage !== 'none') return null; const c = rgb(s.backgroundColor); if (c.length && (c[3] ?? 1) > 0) { st.push(c); if ((c[3] ?? 1) === 1) break; } } return st.reverse().reduce((b, c) => over(c, b), [255, 255, 255]); };
  const bad = [];
  for (const e of document.querySelectorAll('.side *, .topbar *, .subnav *, #main *')) {
    if (![...e.childNodes].some(n => n.nodeType === 3 && n.textContent.trim())) continue;
    const r = e.getBoundingClientRect(), s = getComputedStyle(e);
    if (!r.width || s.visibility === 'hidden' || e.closest('.pv-app,.pv-login,.ds-card,svg,[aria-hidden=true],[disabled],option,select,.g-chart,.g-legend') || [...function*(x) { for (; x; x = x.parentElement) yield x; }(e)].some(x => getComputedStyle(x).opacity < 1)) continue;
    const b = back(e); if (!b) continue;
    const c = over(rgb(s.color), b), x = lum(c), y = lum(b), k = (Math.max(x, y) + .05) / (Math.min(x, y) + .05), big = parseFloat(s.fontSize) >= 24 || parseFloat(s.fontSize) >= 18.6 && s.fontWeight >= 700;
    if (k < (big ? 3 : 4.5)) bad.push(`${k.toFixed(2)} ${e.tagName}.${e.className} "${e.textContent.trim().slice(0, 30)}"`);
  }
  return [...new Set(bad)];
}"""


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--magnupd", required=True)
    ap.add_argument("--web", required=True)
    ap.add_argument("--shots")
    a = ap.parse_args()
    shots = Path(a.shots) if a.shots else None
    if shots:
        shots.mkdir(parents=True, exist_ok=True)
    bad = []

    def check(what, ok, more=""):
        print(("ok    " if ok else "FAIL  ") + what + (f": {more}" if more and not ok else ""))
        if not ok:
            bad.append(what)

    srv = Server(a.magnupd, a.web, Path(tempfile.mkdtemp(prefix="panel-nav-")))
    try:
        srv.accounts(["umit", "ayse", "derya"])
        subprocess.run([a.magnupd, "-c", str(srv.cfg), "user", "set-role", "umit", "owner"], check=True, capture_output=True)
        chrome = "/opt/pw-browsers/chromium"
        with sync_playwright() as pw:
            b = pw.chromium.launch(executable_path=chrome if Path(chrome).is_file() else None, args=["--no-sandbox"])
            for lang, theme, w, h in (("tr", "light", 1440, 900), ("en", "dark", 1440, 900), ("tr", "dark", 390, 844), ("en", "light", 390, 844)):
                at = f"{lang} {theme} {w}"
                c = b.new_context(viewport={"width": w, "height": h}, locale={"tr": "tr-TR", "en": "en-US"}[lang], color_scheme=theme)
                p = c.new_page()
                errors = []
                p.on("pageerror", lambda e: errors.append(str(e)))
                p.on("requestfailed", lambda r: errors.append("request " + r.url) if "/panel/" in r.url else None)
                p.goto(srv.base + "/dashboard")
                p.locator("#l-user").fill("umit")
                p.locator("input[type=password]").first.fill("parola123")
                p.keyboard.press("Enter")
                p.wait_for_selector(".sum")
                check(f"{at}: the typeface comes from the server", p.evaluate("async () => { await document.fonts.ready; return [...document.fonts].filter(f => f.family === 'Manrope' && f.status === 'loaded').length > 0; }"))
                pages = p.evaluate("NAV.flatMap(g => g[3].map(x => x[0]))")
                check(f"{at}: nine sections", p.locator("#side-nav .nav").count() == 9)
                for k in pages:
                    p.goto(srv.base + "/dashboard#" + k)
                    p.wait_for_function("k => (location.hash === '#' + k) && document.querySelector('#main h1') && !document.querySelector('#main .sk')", arg=k, timeout=15000)
                    wide = p.evaluate("document.documentElement.scrollWidth - innerWidth")
                    head = p.locator("#main h1").first.inner_text()
                    here = p.locator("#side-nav .nav.on").count() == 1 and (p.locator("#sub a").count() == 0 or p.locator("#sub a.on").get_attribute("href") == "#" + k)
                    faint = p.evaluate(CONTRAST)
                    ok = wide <= 0 and here and not errors and not p.locator("#main .g-empty b", has_text="yüklenemedi").count() and not faint
                    check(f"{at}: {k} ({head})", ok, f"wide {wide}, marked {here}, {errors}, faint {faint[:6]}")
                    errors.clear()
                    if shots:
                        p.screenshot(path=str(shots / f"{k}-{lang}-{theme}-{w}.png"))
                p.goto(srv.base + "/dashboard#overview")
                p.wait_for_selector(".sum")
                links = p.eval_on_selector_all("#main a[href^='#']", "x => x.map(a => a.getAttribute('href').slice(1).split('?')[0])")
                check(f"{at}: every link of the overview leads to a page", bool(links) and all(x in pages for x in links), str([x for x in links if x not in pages]))
                p.keyboard.press("Control+k")
                p.keyboard.type("smtp", delay=15)
                p.keyboard.press("Enter")
                p.wait_for_function("location.hash === '#mail'")
                check(f"{at}: search finds a page by another name", p.locator(".cmd").count() == 0)
                p.click("#find")
                p.keyboard.type("dery", delay=15)
                p.wait_for_selector(".cmd a[href*='derya']")
                p.keyboard.press("ArrowDown") if p.locator(".cmd a[aria-selected=true][href*='derya']").count() == 0 else None
                p.keyboard.press("Enter")
                p.wait_for_function("location.hash.startsWith('#users?q=derya')")
                p.wait_for_selector("#u-box td")
                check(f"{at}: search finds a person", "derya" in p.locator("#u-box").inner_text() and "ayse" not in p.locator("#u-box").inner_text(), p.locator("#u-box").inner_text()[:80])
                p.keyboard.press("Control+k")
                p.keyboard.press("Escape")
                check(f"{at}: Escape closes the search", p.locator(".cmd").count() == 0)
                check(f"{at}: no errors", not errors, str(errors))
                c.close()
            b.close()
    finally:
        srv.stop()
    print("\n" + ("ALL OK" if not bad else f"{len(bad)} FAILED"))
    sys.exit(bool(bad))


if __name__ == "__main__":
    main()
