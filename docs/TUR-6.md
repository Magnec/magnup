# Tur 6: Tak-çalıştır kurulum ve yönetim paneli (0.8.0)

Karar: [0035](kararlar/0035-tak-calistir-kurulum-ve-web-panel.md). Kurulum belgesi: [SUNUCU-KURULUM.md](SUNUCU-KURULUM.md).

## Neden
0.7.0'ı kurmak alan adı ve e-posta parametresi, SMTP ayarı ve komut satırı istiyordu. Proje sahibi ilk kurulumda takıldı ("mail gelmedi").

## Yapılanlar
- **Tek satır kurulum:** `curl -fsSL https://magnup.com/kur | sh` (`packaging/server/kur.sh`, POSIX sh, parametresiz). Paketteki `install.sh` aynı betiktir.
- **Kurulum ekranı:** `/kurulum`, tek kullanımlık anahtarla korunur. Adımlar: ad → alan adı (canlı DNS kontrolü) → yönetici → e-posta → kayıt kuralı → özet. Alan adı verilirse sunucu Let's Encrypt sertifikasını alıp kendini yeniden başlatır; sayfa hazır olunca kendiliğinden panele geçer.
- **Yönetim paneli:** `/yonetim` — genel bakış, kullanıcılar (rol, onay, silme), davetler (paylaşım mesajıyla), kanallar, e-posta (yöntem, DNS kayıtları ve canlı kontroller, deneme), ayarlar.
- **E-posta yöntemleri:**
  - Doğrudan gönderim: MX araması + DKIM imzası magnupd'nin içinde.
  - Postfix: Root yardımcısı (`magnupd-helper.path`) kurar; imzayı magnupd atar.
  - Harici SMTP ya da e-postasız.
  - Gönderilemeyen kod yine kayda yazılır.
- **Ayarlar veritabanında** (`settings` tablosu). Eski `magnupd.toml` ayarları ilk açılışta taşınır.
- **Güvenlik:**
  - Kurulum bitmeden uygulamadan kayıt alınmaz (`registration: closed` görünür).
  - Sunucu sahibi yalnızca kurulum ekranında belirlenir.
  - Panel yalnızca owner/admin rolüne açık.
  - Son sahip kendini düşüremez, sahip hesabı silinemez.
- **Sertifika güvenliği:** Ek alan adları (ör. magnup.com) DNS bu sunucuyu göstermiyorsa sertifikaya eklenmez. Aksi halde tek bir eksik ad bütün sertifikayı bozardı.
- **İndirme sitesi:** Ek alan adında tanıtım sayfası, `/kur`, `/indir/*`, `/api/dist`.
- **Davet sayfası:** `/davet/KOD` — uygulamayı indir, sunucu ekle, kodu gir.
- **Servis:** `Restart=always`; ayar değişince süreç kendini kapatır, systemd açar.
- **Komut:** `magnupd setup-url` — kurulum ya da panel adresini yazar.

## Testler
- `crates/magnupd/tests/web.rs`: kurulum anahtarı, kurulum öncesi kayıt kapalı, kurulumun tamamlanması, tekrar kullanılamaması, panel girişi, davetle kayıt, hesap onayı, rol yetkileri, ayarlar, e-posta ayarı (parola geri gönderilmez, boş parola eskisini korur), deneme e-postası hatası, kanal ve kullanıcı silme, indirme sitesi.
- Chrome ile kurulum sihirbazı ve paneldeki tüm sayfalar uçtan uca gezildi; JavaScript hatası yok.
- Toplam 95 test geçiyor, clippy temiz.

## Var olan 0.7.0 kurulumunu güncellemek
Paketi kopyalayıp `./install.sh` çalıştırmak yeterli. Eski ayar dosyası (`tls.mode = "acme"`) korunur, alan adı ayarlardan okunur. Kurulum ekranının adresi (`https://chat.magnup.com/kurulum#…`) betiğin sonunda yazılır.

## magnup.com web sitesi (ayrı proje, karar 0036)
- Site `site/` altında, magnupd'den ayrı. İlk denemede magnupd'nin içine gömülmüştü; proje sahibinin itirazı üzerine çıkarıldı.
- **İlk sürüm (geri çekildi):** IRC ağırlıklıydı, protokolü anlatmıyordu; proje sahibi "amatör" buldu. Baştan yazıldı.
- **Yeni yön (proje sahibinin kararları):** teknik ve topluluk odaklı; site insanların kendi sunucusunu kurmaya ısındığı ilk temas noktası. Açık protokol öne çıkar. Uçtan uca şifreleme yol haritasında; görüntülü görüşme "altyapı hazır, yakında". Sitede bugün olmayan hiçbir şey "var" gibi yazılmaz.
- **Bölümler (ana sayfa):** giriş (gerçek ekran görüntüsü, tek satır kurulum), 01 Platform (istemci, protokol, sunucu mimari çizimi; mobilde dikey çizim), 02 Protokol (gerçek `magnup/1` çerçeveleri), 03 İletişim (sohbet, sesli odalar, görüntülü "yakında"), 04 Gizlilik ("Açık olalım" kutusu: E2EE yok, sunucuyu işleten okuyabilir), 05 Sunucu kur (terminal, 3 adım, sihirbaz ve panel görüntüleri), 06 Uygulama (temalar, klasik görünüm, IRC köprüsü yalnızca burada), 07 Yol haritası (Bugün / Sırada / Planlanan), 08 İndir, 09 SSS. Türkçe ve İngilizce.
- **Diğer sayfalar:** `/protokol` (PROTOCOL.md paketlenirken `build_protokol.py` ile HTML'e çevrilir; içindekiler sütunu), `/gizlilik` (KVKK taslağı, şifreleme maddesi eklendi).
- **Dosyalar:** `index.html`, `style.css` (tasarım sistemi), `site.js` (dil, kopyala, indirme listesi), `protokol.tpl.html`, `build_protokol.py`, `fonts/` (Manrope, JetBrains Mono, OFL), `img/` (sahnelenmiş gerçek ekran görüntüleri). Dış kaynak, çerez ve izleme yok.
- **Resmi sunucuda:** Caddy magnup.com'u sunar, chat.magnup.com'u magnupd'ye aktarır (`tls.mode = "proxy"`).
- **Kurulum:** `magnup-site-SÜRÜM.tar.gz` → `./kur-site.sh`.
- **Paket içeriği:** site, `kur` (sunucu kurulum betiği), `indir/` (magnupd, uygulama .deb'i, `surumler.json`).
- **Yerel deneme:** Caddy ile `/`, `/protokol`, `/gizlilik`, `/kur` (text/plain), fontlar, görüntüler ve `/indir/surumler.json` çalıştı; Caddy üzerinden WebSocket bağlantısı çalıştı. Chrome'da masaüstü (TR/EN) ve mobil (390 px) görüntüler incelendi, JS hatası yok.
- **Açık noktalar:**
  - İletişim adresi verilmedi.
  - SSS'deki "şu an ücretsiz" yanıtı proje sahibinin onayını bekliyor.
  - Gizlilik metni taslak.
