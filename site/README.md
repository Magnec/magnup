# magnup.com sitesi

Resmi tanıtım ve indirme sitesi. Sunucu programından (magnupd) ayrıdır; kendi sunucusunu kuranlara gitmez.

| Dosya | Ne |
|---|---|
| `index.html` | Ana sayfa (TR/EN) |
| `style.css`, `site.js` | Ortak görünüm; dil, kopyala, indirme listesi |
| `doc.tpl.html`, `build_doc.py` | `/protocol`, `/game-api`, `/encryption`, `/bots` (+ `/en/bots`), `/changelog` (+ `/en/changelog`) sayfaları: `protokol/PROTOCOL.md`, `docs/OYUN-API.md`, `docs/SIFRELEME.md`, `docs/BOT-API(.en).md`, `CHANGELOG(.en).md` paketlenirken HTML'e çevrilir (üst menü ve alt bilgi `index.html`'den alınır). Ana sayfadaki `data-auto="version"` ve `data-auto="methods"` alanları da bu adımda güncellenir |
| `content/*.tr.md`, `content/*.en.md` | Sitenin kendi sayfaları (karar 0060): `/privacy`, `/terms`, `/imprint`, `/help`, `/self-hosting`, `/brand` ve İngilizceleri `/en/…`. İçlerindeki `{{c:ALAN}}` `company.json`'dan doldurulur |
| `company.json` | Şirketin resmi bilgileri (unvan, adres, MERSİS, KEP, e-postalar, Microsoft Store adresi). Herkese açıktır; boş alanlar sayfada "[doldurulacak]" görünür |
| `blog/*.tr.md`, `blog/*.en.md` | Blog yazıları (`YYYY-AA-GG-ad.dil.md`; başta `title:`, `date:`, `summary:` satırları, boş satır, Markdown). `/blog`, `/en/blog`, RSS `/blog/feed.xml`, `/en/blog/feed.xml` |
| `status.part.html`, `status.json` | `/status`: resmi hizmetleri tarayıcıdan yoklar; bilinen olaylar `status.json`'a elle yazılır |
| `brand/` | Logo dosyaları; paketlenirken ekran görüntüleriyle birlikte `brand/magnup-brand.zip` yapılır |
| `servers.part.html` | `/servers` ve `/en/servers`: chat.magnup.com dizininden canlı okunan sunucu listesi (aynı çerçeveye konur) |
| `fonts/` | Manrope ve JetBrains Mono (OFL) |
| `img/` | Ekran görüntüleri; `tour.mp4` ve `tour-poster.jpg` tanıtım videosu (ekran görüntülerinden ffmpeg ile) |
| `mascot.svg` | Logo |
| `Caddyfile` | magnup.com'u sunar, sohbet adresini magnupd'ye aktarır |
| `install-site.sh` | Resmi sunucuya kurar ya da günceller |

Paket: depo kökünde `./package-site.sh` → `magnup_site-SÜRÜM.tar.gz`. Paketin `www/` klasöründe site, `install` (sunucu kurulum betiği `packaging/server/install.sh`; `curl -fsSL https://magnup.com/install | sh`) ve `download/` (magnupd, uygulama .deb'i, `versions.json`) bulunur.

Sunucuda: `tar xzf magnup_site-SÜRÜM.tar.gz && cd magnup_site-SÜRÜM && ./install-site.sh`
