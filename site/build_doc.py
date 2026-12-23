"""Renders the documents published on magnup.com from their Markdown sources.

   python3 site/build_doc.py OUTDIR

Pages (karar 0045, 0047, 0048): /protocol (protokol/PROTOCOL.md), /game-api (docs/OYUN-API.md),
/encryption (docs/SIFRELEME.md), /bots (docs/BOT-API.md), /en/bots (docs/BOT-API.en.md), /lua
(docs/LUA.md) and /en/lua (docs/LUA.en.md). The header, footer and English strings are taken from
site/index.html, so every page shows the same navigation.

It also writes the numbers that must never go stale into index.html in OUTDIR:
elements with data-auto="version" get "magnupd X.Y.Z", data-auto="methods" the number of
methods in the protocol spec.
"""
import os
import re
import sys

import markdown
from markdown.extensions.toc import slugify_unicode

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
out_dir = sys.argv[1]
index = open(os.path.join(ROOT, "site/index.html"), encoding="utf-8").read()
tpl = open(os.path.join(ROOT, "site/doc.tpl.html"), encoding="utf-8").read()


def between(s, start, end):
    a = s.index(start)
    b = s.index(end, a) + len(end)
    return s[a:b]


header = between(index, '<header class="top"', "</header>")
sprite = between(index, '<svg width="0" height="0"', "</svg>")
footer = between(index, "<footer>", "</footer>")
en = between(index, "SITE.extend({", "});")[len("SITE.extend("):-2]

# Links inside the documents point at files in the repository; on the site they become
# pages, or plain text where the target is not published.
LINKS = [
    (r"\]\((\.\./)?protokol/PROTOCOL\.md(#[^)]*)?\)", lambda m: f"](/protocol{m.group(2) or ''})"),
    (r"\]\((\.\./docs/)?OYUN-API\.md(#[^)]*)?\)", lambda m: f"](/game-api{m.group(2) or ''})"),
    (r"\]\((\.\./docs/)?SIFRELEME\.md(#[^)]*)?\)", lambda m: f"](/encryption{m.group(2) or ''})"),
    (r"\]\((\.\./docs/)?BOT-API\.md(#[^)]*)?\)", lambda m: f"](/bots{m.group(2) or ''})"),
    (r"\]\((\.\./docs/)?BOT-API\.en\.md(#[^)]*)?\)", lambda m: f"](/en/bots{m.group(2) or ''})"),
    (r"\]\((\.\./docs/)?LUA\.md(#[^)]*)?\)", lambda m: f"](/lua{m.group(2) or ''})"),
    (r"\]\((\.\./docs/)?LUA\.en\.md(#[^)]*)?\)", lambda m: f"](/en/lua{m.group(2) or ''})"),
    (r"\]\((\.\./)?CHANGELOG\.en\.md(#[^)]*)?\)", lambda m: f"](/en/changelog{m.group(2) or ''})"),
    (r"\]\((\.\./)?CHANGELOG\.md(#[^)]*)?\)", lambda m: f"](/changelog{m.group(2) or ''})"),
]
# The example blocks' markers (tools/bot-ornekleri.py) are not shown.
MARKERS = re.compile(r"^<!-- /?example[^>]*-->\n", re.M)
UNPUBLISHED = re.compile(r"\[([^\]]+)\]\((?!https?://|/|#)[^)]*\)")

PAGES = [
    dict(
        src="protokol/PROTOCOL.md", out="protocol.html", back="/#developers",
        title="magnup/1 protokol belgesi", title_en="magnup/1 protocol specification",
        desc="magnup/1: Magnup istemcileri ile sunucuları arasındaki açık protokolün tam belgesi.",
        intro_tr="<b>Açık protokol.</b> Bu belge Magnup istemcileri ile sunucuları arasındaki <code>magnup/1</code> protokolünü eksiksiz tanımlar. Kendi istemcini, botunu ya da köprünü yazmak için ihtiyacın olan her şey burada. Teknik terimlerin tutarlı kalması için belge İngilizcedir.",
        intro_en="<b>Open protocol.</b> This document fully specifies <code>magnup/1</code>, the protocol between Magnup clients and servers. Everything you need to write your own client, bot or bridge is here.",
    ),
    dict(
        src="docs/OYUN-API.md", out="game-api.html", back="/#games",
        title="Magnup Oyun API'si", title_en="Magnup Game API",
        desc="Magnup için kendi oyununu yap: oyun botu (hakem) protokolü, oyun sayfası ve JS SDK'sı, masa yöntemleri, örnek oyun.",
        intro_tr="<b>Kendi oyununu yap.</b> Magnup'ta oyunların hakemi sunucudur. Bu rehber yerleşik oyunların nasıl çalıştığını ve senin oyununu Magnup'a nasıl ekleyeceğini anlatır: bir oyun botu kuralları işletir, bir web sayfası tahtayı çizer. Yayına almak için sunucunun yöneticisi onaylar.",
        intro_en="<b>Build your own game.</b> On Magnup the server referees every game. This guide explains how the built-in games work and how to add yours: a game bot runs the rules, a web page draws the board, and the server's admin approves it before it goes live. <i>The guide is written in Turkish; the method names, JSON and code samples read the same in any language, and the protocol spec is in English.</i>",
    ),
    dict(
        src="docs/SIFRELEME.md", out="encryption.html", back="/#privacy",
        title="Uçtan uca şifreleme", title_en="End-to-end encryption",
        desc="Magnup özel mesajlarında uçtan uca şifreleme: nasıl kullanılır, neler şifrelenir, algoritmalar ve bilinen sınırlar.",
        intro_tr="<b>Özel mesajlar uçtan uca şifreli.</b> Bu sayfa şifrelemenin nasıl açıldığını, neyin şifrelendiğini ve neyin şifrelenmediğini, kullanılan algoritmaları ve bilinen sınırları açıkça anlatır.",
        intro_en="<b>Private messages are end-to-end encrypted.</b> Text, files, images and voice messages in private conversations on Magnup servers are encrypted on the sender's device and decrypted on the recipient's devices; the server cannot read them. Since 1.6 every device has its own keys and every message a new one (Signal's X3DH and Double Ratchet: X25519, Ed25519, HKDF-SHA256, AES-256-GCM), so a stolen key does not open earlier messages. A 60-digit safety number lets two people verify each other. An encrypted history backup, unlocked with your recovery passphrase (Argon2id), brings your messages to a new device. Not encrypted end to end: channel messages, reactions, and who wrote to whom and when. <i>The details below are in Turkish.</i>",
    ),
    dict(
        src="docs/BOT-API.md", out="bots.html", back="/#developers",
        title="Magnup Bot API'si", title_en="Magnup Bot API",
        desc="Magnup için bot yaz: eğik çizgi komutları, kartlar, düğmeler ve seçim menüleri, etkileşimler, webhook'lar (Discord, Slack, AzuraCast), Python ve JavaScript kütüphaneleri.",
        intro_tr="<b>Botlar ve webhook'lar.</b> Discord'daki gibi eğik çizgi komutları, kartlar, düğmeler ve seçim menüleri; Python ve JavaScript kütüphaneleri; her sürümde gerçek sunucuya karşı test edilen örnek botlar. Webhook'lar Discord, Slack ve AzuraCast biçimlerini de anlar.",
        intro_en="<b>Bots and webhooks.</b> This is the Turkish guide. <a href=\"/en/bots\">Read it in English →</a>",
    ),
    dict(
        src="docs/BOT-API.en.md", out="en/bots.html", back="/#developers",
        title="Magnup Bot API (English)", title_en="Magnup Bot API",
        desc="Write bots for Magnup: slash commands, embeds, buttons and select menus, interactions, webhooks (Discord, Slack, AzuraCast), Python and JavaScript libraries.",
        intro_tr="<b>Botlar ve webhook'lar.</b> Bu, rehberin İngilizcesi. <a href=\"/bots\">Türkçesini oku →</a>",
        intro_en="<b>Bots and webhooks.</b> Slash commands, embeds, buttons and select menus like on Discord; Python and JavaScript libraries; example bots tested against a real server on every release. Webhooks also understand Discord, Slack and AzuraCast bodies.",
        lang="en",
    ),
    dict(
        src="docs/LUA.md", out="lua.html", back="/#developers",
        title="Magnup Lua betikleri", title_en="Magnup Lua scripts",
        desc="Magnup sunucusunda kapalı kutuda çalışan Lua betikleri: olaylar, komutlar, API, sınırlar ve örnekler.",
        intro_tr="<b>Lua betikleri.</b> Sunucu sahibi yönetim panelinde küçük Lua betikleri yazar: mesajlara, yeni üyelere, komutlara ve zamanlayıcılara tepki verirler. Dosyaya ve ağa erişemezler; her çalışmanın zaman ve bellek sınırı vardır. <a href=\"/en/lua\">English →</a>",
        intro_en="<b>Lua scripts.</b> This is the Turkish guide. <a href=\"/en/lua\">Read it in English →</a>",
    ),
    dict(
        src="docs/LUA.en.md", out="en/lua.html", back="/#developers",
        title="Magnup Lua scripts", title_en="Magnup Lua scripts",
        desc="Lua scripts that run sandboxed inside a Magnup server: events, commands, the API, limits and examples.",
        intro_tr="<b>Lua betikleri.</b> Bu, rehberin İngilizcesi. <a href=\"/lua\">Türkçesini oku →</a>",
        intro_en="<b>Lua scripts.</b> The server owner writes small Lua scripts in the admin dashboard; they react to messages, new members, commands and timers, without file or network access, with time and memory limits on every run. <a href=\"/lua\">Türkçe →</a>",
        lang="en",
    ),
    dict(
        src="CHANGELOG.md", out="changelog.html", back="/#roadmap",
        title="Magnup değişiklikleri", title_en="Magnup changelog",
        desc="Magnup sürümleri: her sürümde neler yeni, neler düzeldi.",
        intro_tr="<b>Değişiklikler.</b> Magnup'ın her sürümünde gelen yenilikler ve düzeltmeler, en yenisi en üstte. <a href=\"/en/changelog\">English →</a>",
        intro_en="<b>Changelog.</b> This is the Turkish list. <a href=\"/en/changelog\">Read it in English →</a>",
    ),
    dict(
        src="CHANGELOG.en.md", out="en/changelog.html", back="/#roadmap",
        title="Magnup changelog", title_en="Magnup changelog",
        desc="Magnup releases: what is new and what was fixed in every version.",
        intro_tr="<b>Değişiklikler.</b> Bu, listenin İngilizcesi. <a href=\"/changelog\">Türkçesini oku →</a>",
        intro_en="<b>Changelog.</b> New features and fixes in every Magnup release, newest first. <a href=\"/changelog\">Türkçe →</a>",
        lang="en",
    ),
    dict(
        src="docs/LISANS.md", out="license.html", back="/",
        title="Magnup lisansı", title_en="Magnup license",
        desc="Magnup özgür yazılımdır: sunucu ve uygulamalar AGPL-3.0, SDK'lar MIT, belgeler CC BY 4.0. Kaynak kodu.",
        intro_tr="<b>Lisans.</b> Magnup'u kullanabilir, inceleyebilir, değiştirip paylaşabilirsin; değiştirilmiş sürümler de açık kalır. <a href=\"/en/license\">English →</a>",
        intro_en="<b>License.</b> This page is in Turkish. <a href=\"/en/license\">Read it in English →</a>",
    ),
    dict(
        src="docs/LISANS.en.md", out="en/license.html", back="/",
        title="Magnup license", title_en="Magnup license",
        desc="Magnup is free software: the server and apps are AGPL-3.0, the SDKs MIT, the documentation CC BY 4.0. Source code.",
        intro_tr="<b>Lisans.</b> Bu, sayfanın İngilizcesi. <a href=\"/license\">Türkçesini oku →</a>",
        intro_en="<b>License.</b> You may use, study, change and share Magnup; modified versions stay open too. <a href=\"/license\">Türkçe →</a>",
        lang="en",
    ),
    dict(
        html="site/servers.part.html", out="servers.html", back="/#community",
        title="Magnup sunucuları", title_en="Magnup servers",
        desc="Herkese açık Magnup sunucuları: topluluklar, oyun sunucuları, sohbet grupları. Ara, kategoriye göre süz, katıl.",
        intro_tr="<b>Sunucu keşfet.</b> Sahipleri listeye katılmış herkese açık Magnup sunucuları. Birini seç, sunucunun kendi sayfasından kaydol ya da uygulamada <i>Sunucu keşfet</i> ekranından ekle. <a href=\"/en/servers\">English →</a>",
        intro_en="<b>Discover servers.</b> Public Magnup servers whose owners chose to be listed. Pick one and sign up on its own page, or add it from the <i>Discover servers</i> screen in the app. <a href=\"/servers\">Türkçe →</a>",
    ),
    dict(
        html="site/servers.part.html", out="en/servers.html", back="/#community",
        title="Magnup servers", title_en="Magnup servers",
        desc="Public Magnup servers: communities, game servers, chat groups. Search, filter by category, join.",
        intro_tr="<b>Sunucu keşfet.</b> Sahipleri listeye katılmış herkese açık Magnup sunucuları. <a href=\"/servers\">Türkçe sayfa →</a>",
        intro_en="<b>Discover servers.</b> Public Magnup servers whose owners chose to be listed. Pick one and sign up on its own page, or add it from the <i>Discover servers</i> screen in the app.",
        lang="en",
    ),
]


def render_html(page):
    """A hand-written page part (the server list) in the same frame as the documents."""
    html = open(os.path.join(ROOT, page["html"]), encoding="utf-8").read()
    values = {
        "TITLE": page["title"], "TITLE_EN": page["title_en"], "DESC": page["desc"],
        "HEADER": header, "FOOTER": footer, "EN": en, "BACK": page["back"],
        "INTRO_TR": page["intro_tr"], "INTRO_EN": page["intro_en"],
        "TOC": "", "CONTENT": html,
    }
    out = tpl.replace(between(tpl, '<svg width="0" height="0"', "</svg>"), sprite)
    # No table of contents: the list uses the whole width.
    out = out.replace('<main class="wrap doc">\n  <aside class="toc">{{TOC}}</aside>', '<main class="wrap doc" style="grid-template-columns:1fr">')
    for k, v in values.items():
        out = out.replace("{{" + k + "}}", v)
    if page.get("lang") == "en":
        out = out.replace('<html lang="tr"', '<html lang="en"', 1)
    path = os.path.join(out_dir, page["out"])
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "w", encoding="utf-8").write(out)
    print(page["out"])


def render(page):
    if "html" in page:
        return render_html(page)
    text = open(os.path.join(ROOT, page["src"]), encoding="utf-8").read()
    for pat, rep in LINKS:
        text = re.sub(pat, rep, text)
    text = UNPUBLISHED.sub(r"\1", text)
    text = MARKERS.sub("", text)
    # Internal decision numbers mean nothing to readers of the site.
    text = re.sub(r" · Karar: [^\n]*", "", text)
    md = markdown.Markdown(
        extensions=["tables", "fenced_code", "toc", "attr_list"],
        extension_configs={"toc": {"toc_depth": "2-3", "slugify": slugify_unicode}},
    )
    html = md.convert(text)
    # One h1 per document: the table of contents lists its sections and subsections.
    sections = md.toc_tokens[0]["children"] if len(md.toc_tokens) == 1 else md.toc_tokens
    toc = []
    for s in sections:
        toc.append(f'<a href="#{s["id"]}">{s["name"]}</a>')
        toc += [f'<a class="sub" href="#{c["id"]}">{c["name"]}</a>' for c in s.get("children", [])]
    values = {
        "TITLE": page["title"], "TITLE_EN": page["title_en"], "DESC": page["desc"],
        "HEADER": header, "FOOTER": footer, "EN": en, "BACK": page["back"],
        "INTRO_TR": page["intro_tr"], "INTRO_EN": page["intro_en"],
        "TOC": "\n".join(toc), "CONTENT": html,
    }
    # The same icon set as the home page (menu button, footer links).
    out = tpl.replace(between(tpl, '<svg width="0" height="0"', "</svg>"), sprite)
    for k, v in values.items():
        out = out.replace("{{" + k + "}}", v)
    if page.get("lang") == "en":
        out = out.replace('<html lang="tr"', '<html lang="en"', 1)
    path = os.path.join(out_dir, page["out"])
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "w", encoding="utf-8").write(out)
    print(page["out"])


for p in PAGES:
    render(p)

# Numbers on the home page that must follow the code.
version = re.search(r'^version = "([^"]+)"', open(os.path.join(ROOT, "Cargo.toml")).read(), re.M).group(1)
spec = open(os.path.join(ROOT, "protokol/PROTOCOL.md"), encoding="utf-8").read()
methods = set()
for line in spec.splitlines():
    if line.startswith("| `"):
        first = line.split("|")[1]
        methods.update(re.findall(r"`([a-z_]+(?:\.[a-z_]+)+)`", first))
home_path = os.path.join(out_dir, "index.html")
if os.path.exists(home_path):
    home = open(home_path, encoding="utf-8").read()
    home = re.sub(r'(data-auto="version"[^>]*>)[^<]*', rf"\g<1>magnupd {version}", home)
    home = re.sub(r'(data-auto="methods"[^>]*>)[^<]*', rf"\g<1>{len(methods)}", home)
    open(home_path, "w", encoding="utf-8").write(home)
    print(f"index.html: magnupd {version}, {len(methods)} metot")
