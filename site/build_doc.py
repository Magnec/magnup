"""Renders the documents published on magnup.com from their Markdown sources.

   python3 site/build_doc.py OUTDIR

Pages (karar 0045, 0047, 0048): /protocol (protokol/PROTOCOL.md), /game-api (docs/OYUN-API.md),
/encryption (docs/SIFRELEME.md), /bots (docs/BOT-API.md), /en/bots (docs/BOT-API.en.md), /lua
(docs/LUA.md) and /en/lua (docs/LUA.en.md). The header, footer and English strings are taken from
site/index.html, so every page shows the same navigation.

Since karar 0060 it also renders the site's own pages from site/content/*.{tr,en}.md (privacy,
terms, imprint, help, self-hosting, brand), the blog (site/blog/*.md, with RSS feeds), the status
page, the brand kit zip and sitemap.xml. {{c:KEY}} in those pages is filled from site/company.json.

It also writes the numbers that must never go stale into index.html in OUTDIR:
elements with data-auto="version" get "magnupd X.Y.Z", data-auto="methods" the number of
methods in the protocol spec.
"""
import datetime
import email.utils
import html as htmllib
import json
import os
import re
import sys
import zipfile

import markdown
from markdown.extensions.toc import slugify_unicode

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
out_dir = sys.argv[1]
index = open(os.path.join(ROOT, "site/index.html"), encoding="utf-8").read()
tpl = open(os.path.join(ROOT, "site/doc.tpl.html"), encoding="utf-8").read()
company = json.load(open(os.path.join(ROOT, "site/company.json"), encoding="utf-8"))
SITE_URL = "https://magnup.com"
MISSING = {"tr": "[doldurulacak]", "en": "[to be filled in]"}


def fill(text, lang):
    """{{c:KEY}} → the value from site/company.json, or a visible placeholder when empty."""
    def one(m):
        v = str(company.get(m.group(1), "") or "").strip()
        return v or MISSING[lang]
    return re.sub(r"\{\{c:([a-z_]+)\}\}", one, text)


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

SITEMAP = []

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


# The site's own pages (karar 0060): one Markdown file per language in site/content/.
CONTENT = [
    dict(name="privacy", back="/",
         tr=("Gizlilik ve KVKK", "magnup.com, resmi Magnup sunucusu ve uygulamalar hangi kişisel verileri neden ve ne kadar süre işler; KVKK kapsamındaki hakların."),
         en=("Privacy Policy", "Which personal data magnup.com, the official Magnup server and the apps process, why and for how long; your rights.")),
    dict(name="terms", back="/",
         tr=("Kullanım koşulları", "Resmi Magnup sunucusunun (chat.magnup.com) ve magnup.com'un kullanım koşulları."),
         en=("Terms of Use", "Terms of use for the official Magnup server (chat.magnup.com) and magnup.com.")),
    dict(name="imprint", back="/", no_toc=True,
         tr=("Künye ve iletişim", "Magnup'ı geliştiren Magnec'in bilgileri ve iletişim adresleri."),
         en=("Imprint and contact", "Details of Magnec, the company behind Magnup, and contact addresses.")),
    dict(name="help", back="/",
         tr=("Yardım merkezi", "Magnup'ı kullanırken aklına takılanlar: hesap, sunucu ekleme, mesajlaşma, görüşmeler, bildirimler, şifreleme, hesap silme ve veriler."),
         en=("Help center", "Common questions about using Magnup: accounts, adding servers, messaging, calls, notifications, encryption, deleting your account and your data.")),
    dict(name="self-hosting", back="/#server",
         tr=("Sunucu rehberi", "Kendi Magnup sunucunu kur ve işlet: gereksinimler, tek komutla kurulum, yönetim paneli, e-posta, bildirimler, güncelleme, yedekler."),
         en=("Self-hosting guide", "Set up and run your own Magnup server: requirements, one-command install, admin dashboard, e-mail, notifications, updates, backups.")),
    dict(name="brand", back="/",
         tr=("Basın ve marka", "Magnup logo dosyaları, renkler, hazır tanıtım metinleri ve marka kullanım kuralları."),
         en=("Press and brand", "Magnup logo files, colours, ready-made copy and brand usage rules.")),
]
for c in CONTENT:
    for lang in ("tr", "en"):
        title, desc = c[lang]
        other = "en" if lang == "tr" else "tr"
        PAGES.append(dict(
            src=f"site/content/{c['name']}.{lang}.md", fill=True, lang=lang, no_toc=c.get("no_toc", False),
            out=(f"{c['name']}.html" if lang == "tr" else f"en/{c['name']}.html"),
            alt=(f"/en/{c['name']}" if lang == "tr" else f"/{c['name']}"),
            back=c["back"], title=title, title_en=c["en"][0], desc=desc,
        ))
PAGES += [
    dict(html="site/status.part.html", out="status.html", back="/", lang="tr", alt="/en/status",
         title="Magnup durum", title_en="Magnup status",
         desc="Resmi Magnup sunucusunun, web uygulamasının, sunucu dizininin ve bildirim ağ geçidinin canlı durumu."),
    dict(html="site/status.part.html", out="en/status.html", back="/", lang="en", alt="/status",
         title="Magnup status", title_en="Magnup status",
         desc="Live status of the official Magnup server, the web app, the server directory and the notification gateway."),
]


def write_page(page, toc, content):
    """Puts a page's content into the shared frame and writes it to OUTDIR/page["out"]."""
    lang = page.get("lang", "tr")
    values = {
        "TITLE": page["title"], "TITLE_EN": page["title_en"], "DESC": page["desc"],
        "HEADER": header, "FOOTER": footer, "EN": en, "BACK": page["back"],
        "INTRO_TR": page.get("intro_tr", ""), "INTRO_EN": page.get("intro_en", ""),
        "TOC": toc, "CONTENT": content,
    }
    # The same icon set as the home page (menu button, footer links).
    out = tpl.replace(between(tpl, '<svg width="0" height="0"', "</svg>"), sprite)
    if not toc:
        # No table of contents: the content uses the whole width.
        out = out.replace('<main class="wrap doc">\n  <aside class="toc">{{TOC}}</aside>', '<main class="wrap doc" style="grid-template-columns:1fr">')
    if not page.get("intro_tr") and not page.get("intro_en"):
        out = re.sub(r'\s*<div class="intro tr-only"[^\n]*\n\s*<div class="intro en-only[^\n]*', "", out)
    for k, v in values.items():
        out = out.replace("{{" + k + "}}", v)
    # A page written in one language (karar 0060): the TR/EN switch goes to the other version,
    # and the page opens with its own language whatever the visitor chose before.
    attrs = f' data-page-lang="{lang}"' if page.get("alt") or page.get("fixed_lang") else ""
    if page.get("alt"):
        other = "tr" if lang == "en" else "en"
        attrs += f' data-alt-{other}="{page["alt"]}"'
    out = out.replace('<html lang="tr"', f'<html lang="{lang}"{attrs}', 1)
    if page.get("back_label"):
        out = out.replace('<span data-t="back">Ana sayfa</span>', f'<span>{page["back_label"]}</span>', 1)
    if page.get("head"):
        out = out.replace("</head>", page["head"] + "\n</head>", 1)
    path = os.path.join(out_dir, page["out"])
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "w", encoding="utf-8").write(out)
    SITEMAP.append(page["out"])
    print(page["out"])


def render_html(page):
    """A hand-written page part (the server list, the status page) in the same frame."""
    html = open(os.path.join(ROOT, page["html"]), encoding="utf-8").read()
    write_page(page, "", html)


def markdown_to_html(text):
    md = markdown.Markdown(
        extensions=["tables", "fenced_code", "toc", "attr_list", "md_in_html"],
        extension_configs={"toc": {"toc_depth": "2-3", "slugify": slugify_unicode}},
    )
    html = md.convert(text)
    # One h1 per document: the table of contents lists its sections and subsections.
    sections = md.toc_tokens[0]["children"] if len(md.toc_tokens) == 1 else md.toc_tokens
    toc = []
    for s in sections:
        toc.append(f'<a href="#{s["id"]}">{s["name"]}</a>')
        toc += [f'<a class="sub" href="#{c["id"]}">{c["name"]}</a>' for c in s.get("children", [])]
    return html, "\n".join(toc)


def render(page):
    if "html" in page:
        return render_html(page)
    text = open(os.path.join(ROOT, page["src"]), encoding="utf-8").read()
    if page.get("fill"):
        text = fill(text, page.get("lang", "tr"))
    for pat, rep in LINKS:
        text = re.sub(pat, rep, text)
    text = UNPUBLISHED.sub(r"\1", text)
    text = MARKERS.sub("", text)
    # Internal decision numbers mean nothing to readers of the site.
    text = re.sub(r" · Karar: [^\n]*", "", text)
    html, toc = markdown_to_html(text)
    write_page(page, "" if page.get("no_toc") else toc, html)


for p in PAGES:
    render(p)

# ---- blog (karar 0060): site/blog/YYYY-MM-DD-name.{tr,en}.md, a few "key: value" lines, a blank
# line, then Markdown.
MONTHS = {"tr": ["Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim", "Kasım", "Aralık"],
          "en": ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"]}
BLOG_T = {
    "tr": dict(title="Magnup blog", desc="Magnup'tan haberler: yeni sürümler, yol haritası, açık kaynak.", rss="RSS akışı",
               intro="Yeni sürümler, yol haritası ve Magnup'ın arkasındaki kararlar. Yeni yazılardan haberdar olmak için RSS akışını okuyucuna ekle.",
               read="Devamını oku", all="Bütün yazılar"),
    "en": dict(title="Magnup blog", desc="News from Magnup: new releases, the roadmap, open source.", rss="RSS feed",
               intro="New releases, the roadmap and the decisions behind Magnup. Add the RSS feed to your reader to hear about new posts.",
               read="Read more", all="All posts"),
}


def nice_date(d, lang):
    return f"{d.day} {MONTHS[lang][d.month - 1]} {d.year}"


def load_posts(lang):
    posts = []
    folder = os.path.join(ROOT, "site/blog")
    for name in sorted(os.listdir(folder)):
        if not name.endswith(f".{lang}.md"):
            continue
        raw = fill(open(os.path.join(folder, name), encoding="utf-8").read(), lang)
        head, body = raw.split("\n\n", 1)
        meta = dict(line.split(": ", 1) for line in head.splitlines())
        slug = name[len("YYYY-MM-DD-"):-len(f".{lang}.md")]
        posts.append(dict(meta, slug=slug, body=body, date=datetime.date.fromisoformat(meta["date"]), file=name))
    # "order: N" puts a post above others of the same day.
    return sorted(posts, key=lambda p: (p["date"], int(p.get("order", 0)), p["file"]), reverse=True)


def blog(lang):
    t = BLOG_T[lang]
    base = "/blog" if lang == "tr" else "/en/blog"
    other_base = "/en/blog" if lang == "tr" else "/blog"
    feed = f"{base}/feed.xml"
    head = f'<link rel="alternate" type="application/rss+xml" title="{t["title"]}" href="{feed}">'
    posts = load_posts(lang)
    cards = []
    for p in posts:
        url = f"{base}/{p['slug']}"
        html, _ = markdown_to_html(p["body"])
        page = dict(out=f"{base.lstrip('/')}/{p['slug']}.html", back=base, lang=lang, alt=f"{other_base}/{p['slug']}",
                    title=p["title"], title_en=p["title"], desc=p["summary"], head=head, back_label="Blog")
        article = (f'<p class="meta"><time datetime="{p["date"]}">{nice_date(p["date"], lang)}</time></p>\n<h1>{htmllib.escape(p["title"])}</h1>\n'
                   f'<p class="lede">{htmllib.escape(p["summary"])}</p>\n{html}\n<p style="margin-top:2.2em"><a class="btn" href="{base}">{t["all"]}</a></p>')
        write_page(page, "", article)
        cards.append(f'<a class="post-card" href="{url}"><time datetime="{p["date"]}">{nice_date(p["date"], lang)}</time>'
                     f'<h2>{htmllib.escape(p["title"])}</h2><p>{htmllib.escape(p["summary"])}</p><span class="more">{t["read"]} →</span></a>')
    index = (f'<h1>{t["title"]}</h1>\n<p class="lede">{t["intro"]}</p>\n'
             f'<p><a class="btn sm" href="{feed}"><svg class="ic"><use href="#i-wave"/></svg>{t["rss"]}</a></p>\n'
             f'<div class="post-list">{"".join(cards)}</div>')
    write_page(dict(out=f"{base.lstrip('/')}.html", back="/", lang=lang, alt=other_base, title=t["title"], title_en="Magnup blog",
                    desc=t["desc"], head=head), "", index)
    # RSS 2.0
    items = []
    for p in posts:
        link = f"{SITE_URL}{base}/{p['slug']}"
        when = email.utils.format_datetime(datetime.datetime.combine(p["date"], datetime.time(9, 0), datetime.timezone.utc))
        items.append(f"<item><title>{htmllib.escape(p['title'])}</title><link>{link}</link><guid>{link}</guid>"
                     f"<pubDate>{when}</pubDate><description>{htmllib.escape(p['summary'])}</description></item>")
    rss = (f'<?xml version="1.0" encoding="utf-8"?>\n<rss version="2.0"><channel><title>{t["title"]}</title>'
           f'<link>{SITE_URL}{base}</link><description>{htmllib.escape(t["desc"])}</description><language>{lang}</language>'
           + "".join(items) + "</channel></rss>\n")
    path = os.path.join(out_dir, feed.lstrip("/"))
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "w", encoding="utf-8").write(rss)
    print(feed.lstrip("/"))


blog("tr")
blog("en")

# ---- brand kit (karar 0060): the logo files and the screenshots in one zip.
brand_dir = os.path.join(out_dir, "brand")
if os.path.isdir(brand_dir):
    with zipfile.ZipFile(os.path.join(brand_dir, "magnup-brand.zip"), "w", zipfile.ZIP_DEFLATED) as z:
        for f in sorted(os.listdir(brand_dir)):
            if f.endswith((".svg", ".png")):
                z.write(os.path.join(brand_dir, f), f"magnup-brand/logo/{f}")
        img_dir = os.path.join(out_dir, "img")
        for f in sorted(os.listdir(img_dir)) if os.path.isdir(img_dir) else []:
            if f.endswith(".jpg"):
                z.write(os.path.join(img_dir, f), f"magnup-brand/screenshots/{f}")
    print("brand/magnup-brand.zip")

# ---- sitemap.xml and robots.txt
urls = ["/"] + ["/" + re.sub(r"(index)?\.html$", "", u) for u in SITEMAP]
sm = '<?xml version="1.0" encoding="utf-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n'
sm += "".join(f"  <url><loc>{SITE_URL}{u}</loc></url>\n" for u in dict.fromkeys(urls))
sm += "</urlset>\n"
open(os.path.join(out_dir, "sitemap.xml"), "w", encoding="utf-8").write(sm)
open(os.path.join(out_dir, "robots.txt"), "w", encoding="utf-8").write(f"User-agent: *\nAllow: /\nSitemap: {SITE_URL}/sitemap.xml\n")
print("sitemap.xml, robots.txt")

# Fields of site/company.json still empty: the pages show a placeholder; package-site.sh warns.
empty = [k for k, v in company.items() if not k.startswith("_") and k != "microsoft_store_url" and not str(v).strip()]
if empty:
    print("UYARI/WARNING site/company.json: empty fields: " + ", ".join(empty))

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
    # Windows card: the Microsoft Store link once the app is published (site/company.json).
    store = str(company.get("microsoft_store_url", "") or "").strip()
    if store.startswith("https://"):
        button = (f'<a class="btn primary" href="{htmllib.escape(store)}" style="margin-top:6px"><svg class="ic"><use href="#i-download"/></svg>'
                  '<span data-t="d_win_get">Microsoft Store\'dan al</span></a>')
        home = re.sub(r"<!--msstore-->.*?<!--/msstore-->", lambda m: button, home, flags=re.S)
    open(home_path, "w", encoding="utf-8").write(home)
    print(f"index.html: magnupd {version}, {len(methods)} metot")
