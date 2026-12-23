# magnup.com sitesi

Resmi tanıtım ve indirme sitesi. Sunucu programından (magnupd) ayrıdır; kendi sunucusunu kuranlara gitmez.

| Dosya | Ne |
|---|---|
| `index.html` | Ana sayfa (TR/EN), `/privacy` dahil |
| `style.css`, `site.js` | Ortak görünüm; dil, kopyala, indirme listesi |
| `doc.tpl.html`, `build_doc.py` | `/protocol`, `/game-api`, `/encryption`, `/bots` (+ `/en/bots`), `/changelog` (+ `/en/changelog`) sayfaları: `protokol/PROTOCOL.md`, `docs/OYUN-API.md`, `docs/SIFRELEME.md`, `docs/BOT-API(.en).md`, `CHANGELOG(.en).md` paketlenirken HTML'e çevrilir (üst menü ve alt bilgi `index.html`'den alınır). Ana sayfadaki `data-auto="version"` ve `data-auto="methods"` alanları da bu adımda güncellenir |
| `servers.part.html` | `/servers` ve `/en/servers`: chat.magnup.com dizininden canlı okunan sunucu listesi (aynı çerçeveye konur) |
| `fonts/` | Manrope ve JetBrains Mono (OFL) |
| `img/` | Ekran görüntüleri |
| `mascot.svg` | Logo |
| `Caddyfile` | magnup.com'u sunar, sohbet adresini magnupd'ye aktarır |
| `install-site.sh` | Resmi sunucuya kurar ya da günceller |

Paket: depo kökünde `./package-site.sh` → `magnup_site-SÜRÜM.tar.gz`. Paketin `www/` klasöründe site, `install` (sunucu kurulum betiği `packaging/server/install.sh`; `curl -fsSL https://magnup.com/install | sh`) ve `download/` (magnupd, uygulama .deb'i, `versions.json`) bulunur.

Sunucuda: `tar xzf magnup_site-SÜRÜM.tar.gz && cd magnup_site-SÜRÜM && ./install-site.sh`
