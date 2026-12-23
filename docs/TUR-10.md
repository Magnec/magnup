# Tur 10: Aramalar, engelleme, kanal yazma izinleri, ekran paylaşımı

**Durum:** Tamamlandı (19.12.2026), sürüm 1.2.0
**Karar:** [0042](kararlar/0042-tur-10-kapsami.md)

## İstenenler ve kararlar

1.1.0 kurulduktan sonra proje sahibi şunları bildirdi. Kararlar (AskUserQuestion): arama izni varsayılanı "Herkes", engelleme "Discord gibi", yeni kanal "açarken ben seçeyim", ekran paylaşımı "Meet gibi otomatik". İş sürerken eklenenler: kanalda kimlerin yazabileceği (Discord gibi), Android'de sesli odaya girerken çökme.

| # | İstek | Durum |
|---|---|---|
| 1 | Hiç konuşmamış iki kişide arama kabul edilince bir şey olmuyor | Düzeltildi: kabulde özel pencere açılıp görüşme orada başlıyor |
| 2 | Aramalara izin ver/verme ayarı | Hesabım → Beni kim arayabilir? (Herkes / Yalnızca konuştuklarım / Kimse) |
| 3 | Kişi engelleme | Discord gibi; üye menüsünde Engelle, Hesabım'da engellenenler |
| 4 | Başkalarının profil görseli görünmüyor | Düzeltildi (yerel resim her bağlanışta sunucuya gider) |
| 5 | Mobilde menü ve + simgeleri yok | Düzeltildi (simge yazı tipi önbelleği) |
| 6 | Yeni kanalı üyeler hemen görsün mü? | Kanal açarken "Herkesi ekle" |
| 7 | Ekran paylaşımı randımansız | Siyah ekran hatası düzeltildi; Meet gibi keskin/akıcı modlar; masaüstünde ekran büyük |
| 8 | Görsel yeni sekme yerine pencerede | Uygulama içi görsel penceresi |
| 9 | Tepki listesi kısa olsun, tıklayınca açılsın; soluk | Yeni seçici; çubuk kısaldı |
| 10 | Kanala kimlerin yazabileceği (salt okunur) | Herkes / Salt okunur / Seçili roller |
| 11 | Android çökmesi (FOREGROUND_SERVICE_MICROPHONE) | Düzeltildi |

## Nasıl yapıldı

### Aramalar
- İstemci, arama başlarken (arayan) ve kabul edilirken (aranan) özel sohbet penceresini oluşturup seçiyor.
- Sunucu: `users.call_policy` (everyone | contacts | nobody). "contacts": aranan kişinin arayana özel mesajla en az bir kez yazmış olması (📞 arama kayıtları sayılmaz). İzin yoksa `call.start` → `forbidden`.

### Engelleme
- Sunucu: `blocks` tablosu (v11). `user.block`, `user.unblock`, `privacy.set`; `ready`'de `blocks` ve `privacy`; kendi cihazlarıma `blocks.changed`, `privacy.changed`.
- Engelleyen ya da engellenen tarafta: özel mesaj `forbidden` (engellenene "iletilemedi"), arama `forbidden` ("arama kabul etmiyor" ile aynı), titretme `delivered:false`, yazıyor göstergesi ve telefon bildirimi gitmez.
- İstemci: kanallarda engellenen kişinin mesajı katlanır ("Göster" ile açılır), okunmamış sayılmaz, bildirim vermez; özel pencerede yazma kutusu yerine "engelledin · Engeli kaldır"; arama düğmeleri gizli.

### Profil görselleri
Profil sayfasındaki resim artık her Magnup sunucusuna bağlanışta, sunucuda resim yoksa yükleniyor. Profil sayfasındaki eski "şimdilik sadece sizde görünür" yazısı düzeltildi.

### Simgeler
`magnupd` ve app.magnup.com (Caddy) yazı tiplerini artık önbelleğe aldırmıyor (`no-cache` + ETag). Yalnızca ana ekran simgeleri bir gün tutuluyor. 1.1.0'dan kalan önbellek en geç bir günde biter; hemen düzelsin istenirse sayfa bir kez yenilenir.

### Kanallar
- `channel.join` (yeni kanal): `add_everyone` (kanalı görebilen herkes üye olur, `channel.joined` alır) ve `write`/`write_roles`.
- `channel.update`: `write: everyone | managers | roles`, `write_roles: [id]`. Üyelere `channel.write {name, write}`; kanal durumunda `write {mode, roles}`.
- İzin hesaplaması: kanalı yöneten (MANAGE_CHANNEL) herkes kanalda yazar, dizide yanıtlar, dosya ekler.
- İstemci: ortak "Kimler yazabilir?" seçicisi (kanal açma ve kanal ayarları); yazamayan kişiye açıklama.

### Ekran paylaşımı
- **Siyah ekran:** gelen her görüntü kanalı kendi akışına bağlanıyor (önce gönderenin ortak akışına bağlanıyordu; kamera kapalıyken ekran oynatılmıyordu). Telefon öykünmesinde doğrulandı: 1920×1080, 15 kare/sn, kayıp yok, görüntü ekranda.
- **Meet gibi:** yakalama en fazla 1920×1080. Keskin mod: 1080p korunur, 15 kare/sn, 2 Mbit/sn, tarayıcıda `contentHint = detail`. Akıcı mod: 30 kare/sn, 720p'ye kadar, 3,5 Mbit/sn, `motion`. Paylaşırken Tт / 🎞 düğmesiyle geçilir.
- **Sunucu:** ekran için anahtar kare isteği en fazla 1,5 sn'de bir; paket boşluğunda FIR yerine PLI.
- **Yerleşim:** ekran varken oda sohbet sütununun ~%70'ini alıyor, kişi şeridi alanın beşte biriyle sınırlı.

### Görseller ve tepkiler
- `image_viewer.dart`: tam ekran pencere, yakınlaştırma/sürükleme, oklar, Esc.
- Emoji seçici menü öğesi yerine açılır pencere (soluk görünme bitti); kısa liste + tam liste (sık kullanılanlar, sunucu, Yüzler, Jestler, Kalpler ve semboller, Etkinlik ve nesneler, Doğa ve yemek). Yazma alanındaki emoji düğmesi tam listeyle açılır.
- Mesaj çubuğu: Tepki, Yanıtla, Dizi, Düzenle, ⋯ (Sabitle, Kaydet, Sil, İlet, Hatırlat, Kopyala, Şikâyet).

### Android
`MagnupService`: mikrofon türü yalnızca RECORD_AUDIO verilmişse; Android reddederse REMOTE_MESSAGING'e düşer, o da olmazsa sessizce durur. Dart tarafı hizmeti sesli oda bağlandıktan sonra başlatıyor.

## Protokol
`user.block`, `user.unblock`, `privacy.set`, `ready.blocks/privacy`, `blocks.changed`, `privacy.changed`, `call.start` izin hatası, `channel.join add_everyone/write`, `channel.update write`, `channel.write`, `ChannelState.write`: [PROTOCOL.md](../protokol/PROTOCOL.md).

## Denetim
- `cargo clippy --workspace --all-targets` uyarısız; bütün testler geçiyor. Yeni testler: `who_may_call_and_blocking` (voice), `channels_for_everyone_and_who_may_write` (server).
- `flutter analyze` temiz.
- Playwright ile: masaüstünden ekran paylaşımı → telefon izleyici (görüntü ve ölçüm), arama başlatma ve kabul (iki masaüstü, daha önce yazışmamış hesaplar), tepki seçici, görsel penceresi, kanal açma ekranı.

## Kurulum
`./magnup-guncelle.sh` (her zamanki gibi). Veritabanı ilk açılışta v11'e geçer (yeni tablo ve sütun; veri değişmez). Android'de 1.2.0 APK'sı kurulmalı.
