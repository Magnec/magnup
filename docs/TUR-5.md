# Tur 5: magnupd — Magnup sunucusu (ilk sürüm)

Kararlar: [0032](kararlar/0032-hesap-eposta-ve-davet.md), [0033](kararlar/0033-sunucu-ilk-surum-kapsami.md), [0034](kararlar/0034-protokol-json-websocket.md), barındırma [0031](kararlar/0031-barindirma-ovh-vps2.md) (Hetzner CX23, Debian 13).

## Aşamalar
| # | Aşama | İçerik |
|---|---|---|
| 1 | Belgeler | Kararlar, protokol (İngilizce), bu plan |
| 2 | Sunucu çekirdeği | WebSocket + HTTP, SQLite, hesap, e-posta doğrulama, davet, oturumlar, komut satırı yönetimi |
| 3 | Sohbet | Kanal, mesaj, geçmiş, özel mesaj, yetkiler ve moderasyon, tepki/yanıt/düzenle/sil, yazıyor, okundu, varlık |
| 4 | Medya | Avatar, profil, dosya/resim yükleme ve sunma |
| 5 | İstemci | Masaüstü uygulamada Magnup hesabı: kayıt, doğrulama, giriş; mevcut arayüzün Magnup sunucusuyla çalışması |
| 6 | Sesli odalar | SFU + TURN, WebRTC istemcisi, oda arayüzü |
| 7 | Kurulum | `install.sh` (Debian 13), systemd, TLS, güvenlik duvarı, yedek; sunucuya kurulum ve test |

## Kurulumda proje sahibinden istenecekler
- Hizmet adresi (`magnup.com` / `chat.magnup.com`) ve DNS kaydı
- E-posta gönderimi için SMTP bilgileri (mevcut posta sunucusu olabilir)

## Durum (0.7.0)

| # | Aşama | Durum |
|---|---|---|
| 1 | Belgeler | ✅ |
| 2 | Sunucu çekirdeği | ✅ `crates/magnupd` — axum, SQLite (WAL), argon2id parolalar, jetonların yalnızca SHA-256 özeti saklanır |
| 3 | Sohbet | ✅ kanal, özel mesaj, geçmiş, roller ve moderasyon, tepki/yanıt/düzenle/sil, yazıyor, okundu eşlemesi, varlık |
| 4 | Medya | ✅ dosya/resim yükleme (25 MB, kişi başı 1 GB), avatar (ortadan kare, 256 px PNG) |
| 5 | İstemci | ✅ çekirdek + arayüz (aşağıda) |
| 6 | Sesli odalar | ✅ sunucu (str0m SFU) + uygulama (flutter_webrtc) |
| 7 | Kurulum | 0.7.0 betiği kuruldu; yerini Tur 6'daki tak-çalıştır kurulum aldı ([TUR-6](TUR-6.md)) |

### Sunucu (`crates/magnupd`)
- `magnupd serve | init | invite create/list/revoke | user list/set-role/reset-password/verify | backup`
- İlk kayıt olan hesap sunucunun sahibi (owner) olur. İlk davet kodu kurulumda komut satırından üretilir.
- Yeni hesaplar `default_channels` içindeki kanallara (varsayılan `#genel`) otomatik girer; kanalı ilk açan founder olur.
- Sunucu sahibi ve yöneticiler her kanalda founder yetkisindedir.
- SMTP ayarlı değilse doğrulama kodları sunucu kaydına yazılır (`journalctl -u magnupd`), yönetici `magnupd user verify` ile de doğrulayabilir.
- Yüklenen dosyalar `data_dir/files` altında; HTML vb. hiçbir zaman sayfa olarak sunulmaz (yalnızca resim/ses/video satır içi, diğerleri indirme).
- Testler: `cargo test -p magnupd` — kayıt/doğrulama/giriş/oturumlar, parola sıfırlama, sohbet ve özel mesaj, roller ve moderasyon, yükleme ve avatar, hız sınırı; sesli oda testi iki str0m istemcisinin birbirini duyduğunu doğrular.

### Sesli odalar
- Tek UDP portu (varsayılan 50000), ICE-lite: sunucunun genel IP'si olduğu için NAT arkasındaki istemciler doğrudan ulaşır.
- Ses çözülmez/karıştırılmaz; Opus paketleri olduğu gibi iletilir. Konuşan kişi ses seviyesi uzantısından (RFC 6464) bulunur.
- **Ertelenen:** gömülü TURN sunucusu. UDP'nin tamamen kapalı olduğu ağlarda (bazı şirket ağları) ses bağlanmaz. Gerekirse sonraki turda eklenecek (`SUNUCUYA-ERTELENENLER.md`).

### İstemci
- Çekirdek (`magnup-core/src/magnup.rs`) taşıyıcıdır: WebSocket, `hello`, jetonla oturum sürdürme, yeniden bağlanma, HTTPS dosya yükleme. Protokol olayları arayüze olduğu gibi iletilir; anlamlandırma Flutter tarafında tek yerde (`app/lib/core/magnup_ops.dart`), böylece masaüstü ve mobil aynı kodu kullanır.
- Oturum jetonu işletim sisteminin anahtarlığında saklanır (parolalar gibi).
- "Sunucu ekle" önce türü sorar: Magnup sunucusu (önerilen) ya da IRC ağı.
- Giriş / kayıt (davet kodu) / e-posta doğrulama / parolamı unuttum ekranları.
- Mesaj geçmişi sunucudan gelir (pencere açılınca son 60 mesaj; bağlantı koptuysa kaçırılanlar sessizce eklenir).
- Okundu bilgisi cihazlar arasında eşlenir; okunmamış sayıları sunucudan gelir.
- Dosya/resim gönderme (➕ düğmesi), resimler mesajda görünür, diğer dosyalar indirme kartı.
- Kendi mesajını düzenleme/silme; operatörler kanalda başkalarının mesajını silebilir.
- Avatar ve profil (görünen ad, hakkımda) bağlı tüm Magnup sunucularına gönderilir; herkesin avatarı sunucudan gelir.
- Rahatsız etme ve uzakta durumu sunucuya iletilir.
- `/join /part /topic /kick /ban /unban /op /voice /me /msg /query /whois /list /away /invite` komutları Magnup isteklerine çevrilir; `/invite` (yöneticiler) davet kodu üretir.

### Sesli odalar (uygulama)
- Kanal listesinde "SESLİ ODALAR" bölümü; `+` ile oda açılır. Odada kim var, kim konuşuyor (yeşil halka), kim sessizde görünür.
- Odanın penceresinde "Sese katıl" / "Ayrıl"; bağlıyken sol altta ses çubuğu: mikrofon, sağırlaştır, ayrıl.
- Odaya çift tıklamak doğrudan katılır.
- WebRTC için `flutter_webrtc` (libwebrtc paketle gelir, ~30 MB). `.deb` bağımlılıklarına `libpulse0` eklendi.
- Test: xvfb + PulseAudio boş ses aygıtı + aiortc ile ikinci katılımcı; uygulama bağlandı, iki taraf da odada, sunucu yeniden anlaşmayı yaptı, konuşma göstergesi çalıştı.
