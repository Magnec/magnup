# Tur 22 — Güvenlik düzeltmeleri ve 4.1.0 (karar 0056, 0057)

| İş | Konu | Durum |
|---|---|---|
| A–E | Raporun 159 bulgusu, beş grup | Tamam (birleştirildi) |
| M | İlk kayıtta doğrulama e-postası gitmiyor | Tamam (birleştirildi, docs/EPOSTA.md) |
| R1 | Açık kalanlar: 2FA/anahtar değişiminde parola, doğrulanmış arama bildirimi, TURN, avatar, IRC resimleri, TCP iş parçacıkları | Tamam (birleştirildi) |
| R2 | İlkeller (güncelleyici imzası, Postfix yardımcısı, Caddy, /tmp) ve sahiplere sorulan maddelerin doğrulanması | Tamam (birleştirildi) |
| — | Birleştirme, inceleme, 4.1.0 paketleri | Sürüyor (bağımsız inceleme: aşağıda) |

## Bağımsız inceleme (4.1)

Tarih: 2026-12-23 · `tur22-inceleme` dalı. 4.1 değişiklikleri (`1ea732e..`) kodu yazmamış biri
tarafından, birleştirilmiş kod üzerinde gözden geçirildi.

**Bakılanlar.** Birleştirme çakışmalarının çözümleri (yedi dalın düştüğü dosyalar: panel,
hesap silme, adres sınırları, oyun biletleri, dizin, WebSocket); uçtan uca şifrelemede anahtar
sabitleme / imza / düşüş kuralları; e-posta kodu sınırları ve yarım kayıt; çıkış ve oturum
kapatmanın bağlantıları, TURN'ü ve sesi bitirmesi; passkey alan adı bağlama (Android, web);
arama bildirimi `mac`'i (sunucu, `magnup-push`, Dart, Kotlin; hesabın anahtarla seçilmesi);
Android arama niyetlerinin tek kullanımlık anahtarı; bot yetkilerinin kapalı varsayılanı;
paneldeki rütbe denetimleri ve yedekler; dışa giden isteklerin genel adres denetimi; TURN
sınırları ve oturuma bağlı kimlikler; avatar bütçesi ve taramalar; güncelleyici imzası,
Postfix yardımcısı, Caddy; kayıt e-postasının arka planda gönderilmesi ve yeniden denenmesi.

**Bulunan ve düzeltilen.**
- *Orta (kayıt e-postası):* kodunu girmeden e-posta adresiyle giriş yapan yeni üyeye uygulama
  `auth.resend` ile kod ister ve doğrulama ekranına geçer, ama her ikisine de yazılanı (adresi)
  gönderir; sunucu bu iki yöntemde yalnız kullanıcı adını tanıdığı için kod hiç gitmiyor,
  girilen kod da yanlış sayılıyordu. Bildirilen "ilk kayıtta e-posta gelmiyor, ancak panelden
  gönderilince giriş yapılabiliyor" belirtisine katkıda bulunan ikinci bir yoldu. `auth.resend`
  ve `auth.verify` artık e-posta adresini de kabul eder (4.0 uygulamaları da yararlanır).
  Test: `review41_unverified_login_by_email_gets_a_code`. PROTOCOL, EPOSTA.md, CHANGELOG.
- *Belge:* CHANGELOG'daki 4.0 uyumluluk notu, iki adımlı giriş açıkken passkey eklemenin de
  (kod istendiği için) 4.0 uygulamalarında çalışmadığını söylemiyordu; eklendi.

**Düzeltilmeyen, not edilenler (düşük).**
(4.2'de ilk üç madde kapatıldı: [TUR-24.md](TUR-24.md).)
- Android'de bir aramanın bildirim anahtarı tek kullanımlık: kilitli telefonda tam ekran
  açılışı anahtarı kullandıktan sonra bildirimdeki "Yanıtla" düğmesi bir şey yapmaz (uygulama
  içindeki çalan kart çalışır). Yerel arama bildirimleri hâlâ yalnız arama numarasıyla
  ayrılır (D grubunun notu).
- Yönetici "şimdi yedekle"yi aynı anda çok kez çağırırsa 10 sınırını biraz aşabilir (tehdit
  modelinde yöneticinin hizmet dışı bırakması hata sayılmaz).
- Açık kayıtlı sunucuda kayıt isteği başına bir e-posta görevi ~30 dakikaya kadar yaşar;
  kayıt zaten parola karma maliyetiyle sınırlı olduğundan ayrı bir tavan eklenmedi.
- Sürüm numarası (Cargo, pubspec) henüz 4.0.1; paketleme adımında yükseltilmeli.
- `magnup-push` sunuculardan önce güncellenmeli (eski geçit `mac` alanını reddeder); 4.1
  öncesi sunucuların aramaları uygulama kapalıyken çalmaz. İkisi de belgelerde yazılı.

**Yükseltme denemesi.** Şema 18 kopyası (`/tmp/stage` → ayrı klasör, ayrı portlar) 4.1 debug
sunucusuyla açıldı: `user_version` 34, `integrity_check` ok, yeni sütun ve tablolar var.
Deniz (tr ve en) giriş, `command.list`, `/dice`, `inbox.unread`, `msg.history`, `voice.join`
(oturuma bağlı TURN kimliği), parolasız `account.2fa.enable` → `password_required` (iki
dilde güncelleme ipucuyla), panel sayfaları 200; sahte SMTP sunucusuyla yeni kayıtta kod
e-postası geldi ve kodla hesap açıldı. Kopya silindi.

**Denetimler.** `cargo test --workspace` geçti (magnupd birim 170, sunucu 116, ses 20; ffi
`target/` ile), clippy temiz, `i18n-check` ok; Flutter analyze (kullanımdan kalkanlar dışında)
temiz, `flutter test` 234 geçti, web derlemesi tamam.
