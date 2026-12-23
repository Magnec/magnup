# 0036: magnup.com sitesi ayrı proje (Caddy)

Durum: kabul edildi (18.12.2026, proje sahibi). 0035'in 5. maddesinin yerini alır.

## Sorun
0.8.0'ın ilk paketinde magnup.com sitesi (metin, görseller, gizlilik sayfası, `/kur`, `/indir`) magnupd'nin içine gömülüydü. Sayfa ancak "ek alan adı" girilince görünüyordu, ama dosyalar her kurulumla dağılıyordu. `/gizlilik` gibi adresler başkalarının sunucusunda da resmi metni gösteriyordu. Proje sahibi: "bu site ayrı bir şey olarak yapılsaydı."

## Karar
- magnupd yalnızca sohbet sunucusu. Site ve indirme dosyalarıyla ilgili her şey çıkarıldı; kurulum ekranındaki "ek alan adı" alanı kaldırıldı.
- Site, depoda `site/` altında ayrı bir proje. Kendi paketi var: `./paketle-site.sh` → `magnup-site-SÜRÜM.tar.gz`.
- Resmi sunucuda Caddy hem magnup.com'u sunar hem de chat.magnup.com'u magnupd'ye aktarır. Sertifikaları Caddy alır.
- magnupd bunun için yeni `tls.mode = "proxy"` ile çalışır: `127.0.0.1:8080`, genel adresi `https://<alan adı>`.
- İndirme listesi statik `indir/surumler.json` dosyasından okunur.

## Sonuç
Kendi sunucusunu kuranlar siteyle hiç karşılaşmaz; kurulumları değişmez (`tls.mode = "auto"`). Resmi sunucuda iki ayrı paket kurulur: önce sunucu, sonra site.
