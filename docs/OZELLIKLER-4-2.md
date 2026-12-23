# 4.2 özellikleri: bağlantı kaydı, kanal görünürlüğü ve yeni özellikler

Karar: [0061](kararlar/0061-surum-4-2-0.md) §C ve §D (2, 3, 4, 5, 6, 7). Protokol:
[PROTOCOL.md §38](../protokol/PROTOCOL.md). Şema 35.

Bu belge 4.2'de eklenen şu işleri anlatır: Magnup sunucularında IRC'deki gibi bağlantı kaydı,
herkese açık kanalların herkesin listesinde olması (gizleme, sessize alma, kanal listesi),
sunucuda saklanan kaydedilen mesajlar, Medya ve dosyalar sekmesi, etkinliği takvime ekleme, Neler
yeni penceresi, sistemi izleyen tema, yazı boyutu ve ekran okuyucu düzeltmeleri.

Hepsi geriye uyumlu: 4.1 uygulaması yeni alanları ve olayları görmezden gelir; 4.2 uygulaması
sunucunun `features` listesine bakar ve eski sunucuda 4.1 gibi davranır.

## 1. Bağlantı kaydı (C)

Sorun: Magnup sunucusuna bağlanırken sunucu penceresinde yalnız "chat.magnup.com sunucusuna
bağlanılıyor..." yazıyordu; bağlanıp bağlanmadığı anlaşılmıyordu.

Artık sunucu penceresine adım adım yazılır (örnek):

```
chat.magnup.com sunucusuna bağlanılıyor...
Bağlandı: 203.0.113.5:443
chat.magnup.com ile TLSv1.3/X25519/TLS_AES_256_GCM_SHA384 şifreli bağlantı kuruldu
umit olarak giriş yapılıyor...
Sunucu: Magnup, magnupd 4.2.0 çalıştırıyor
Bu sunucu 2026-11-22 15:53 tarihinde kuruldu
Giriş yapıldı: umit
120 kullanıcı var, 14 kişi çevrimiçi
Görebildiğin 19 kanal var (17 tanesi herkese açık)
- Magnup karşılama metni -
- ...
- Karşılama metninin sonu -
```

- **TLS bilgisi** masaüstünde ve Android'de Rust çekirdeğinden gelir (rustls: sürüm, anahtar
  değişimi grubu, şifre takımı; IRC istemcilerinin yazdığı biçimde). **Web'de** tarayıcı bunları
  sayfaya vermez; yalnız bağlantının `wss://` ile şifreli olduğu yazılır.
- **Sunucu adı, sürüm, kuruluş tarihi** `hello` yanıtından (`ServerInfo.created` yeni). Kuruluş
  tarihi yükseltilen sunucuda ilk hesabın (kurulum ekranında açılan sahibin) tarihidir.
- **Sayılar** `ready.stats` ile gelir: doğrulanmış kişi hesapları, şu an bağlı olanlar,
  görebildiğin kanallar (herkese açıklar ve içinde olduğun kapalılar) ve herkese açıklar.
  Sayılar yalnız giriş yapmış kişiye gider; `/api/info` sayı vermez (gizlilik).
- **Karşılama metni** (IRC'deki MOTD) sunucunun panelde yazılan karşılama metnidir; yoksa kısa
  açıklaması. Kurallar varsa "Sunucunun kuralları: sunucu menüsü → Kurallar" satırı eklenir.
- **Hata nedenleri:** adres bulunamadı (DNS), zaman aşımı, bağlantı reddedildi, ağ hatası,
  sertifikaya güvenilmiyor, güvenli bağlantı kurulamadı, adres Magnup sunucusu değil, protokol
  sürümü uyumsuz, giriş reddedildi, sunucu bağlantıyı kapattı. Ayrıntı parantez içinde.
  Çekirdek bunu `client.error {kind, message}` olayıyla bildirir (uygulama içi; protokolün
  parçası değil). Web'de açılamayan bağlantının nedenini tarayıcı söylemez; "Bağlanılamadı
  (internet yok, adres yanlış ya da sunucuya veya sertifikasına ulaşılamıyor)" yazılır.
- **Yeniden deneme:** "5 saniye sonra yeniden bağlanılacak (3. deneme)".
- **Bağlantı durumu her an görünür:** sunucu bağlı değilken o sunucunun her penceresinin
  üstünde bir şerit çıkar: "Bağlantı koptu · 12 sn sonra yeniden denenecek (3. deneme)", son
  hatanın nedeni, **Şimdi dene** ve **Bağlantı kaydı** düğmeleri. Geri sayım saniye saniye
  ilerler; ekran okuyucu şeridi canlı bölge olarak okur.

## 2. Herkese açık kanallar herkesin listesinde (C)

Önceden kanal üyeliği elle katılmaktı: yeni üye yalnız "yeni üyelerin gireceği kanallar"
ayarındakilere girerdi, sonradan açılan kanalı görmek için kanal listesinden katılması
gerekirdi.

Artık (sunucu 4.2):

- `@herkes`'in görebildiği (kapalı olmayan) **her kanalın**, onu görebilen herkes otomatik
  üyesidir. Bağlı olanlar kanal açıldığında (ya da kapalı kanal herkese açıldığında) hemen
  `channel.joined` alır; bağlı olmayanlar bir sonraki girişte, `ready` hazırlanmadan önce
  eklenir. Girişte böyle eklenen kanal **okunmuş** başlar (yükseltilen sunucuda yılların geçmişi
  okunmamış görünmesin diye).
- Botlar ve kanaldan yasaklılar otomatik eklenmez.
- Kanaldan **ayrılan** ya da **atılan** kişi hatırlanır (`channel_optout`); kendisi yeniden
  katılana kadar eklenmez. Kanal listesinden her zaman yeniden katılabilir.
- **Gizleme:** üye istemediği kanalı gizler (`channel.hide`). Üyeliği, okunmamış sayısı ve
  bahsetmeler sürer; kanal listede "Gizlenen kanallar (N)" adlı katlanmış bölüme iner. Gizleme
  sunucuda tutulur, bütün cihazlarda aynıdır. Kanalın sağ tık / uzun basma menüsünden ve
  pencerenin üst menüsünden gizlenir; aynı yerlerden ya da kanal listesinden geri getirilir.
- **Sessize alma:** mevcut sessize alma (`inbox.mute`, sunucuda tutulur) kanal menüsüne
  "Kanalı sessize al / sesini aç" olarak eklendi.
- **Kanal listesi her zaman görünür bir yerde:** kenar çubuğunda "Kanallar" başlığının yanında
  **Kanallara göz at** düğmesi (her zaman). Ayrıca sunucu penceresinde ve sunucu menüsünde.
- Telefonda kanal menüsü uzun basmayla açılır (kanalları sürükleyip düzenleme yetkisi olanlarda
  uzun basma sürüklemedir; onlar için menü pencerenin üst menüsünde).
- Kanal oluşturma penceresindeki "Herkesi ekle" anahtarı 4.2 sunucuda gösterilmez (zaten herkes
  ekleniyor). `add_everyone` protokolde çalışmaya devam eder.
- **Kapalı kanallar değişmedi.**

Proje sahibinin bilmesi gereken karar: kanal açma izni (`CREATE_CHANNELS`) varsayılan olarak
herkeste. 4.2'den sonra herkese açık bir kanal herkesin listesine düştüğü için, kalabalık
sunucularda bu izni yalnız güvenilen rollere vermek iyi olur. (Önceden "herkesi ekle" yalnız
kanal yönetme yetkisi olanlarda çalışıyordu; şimdi herkese açık kanalların hepsi herkese gider.)

Eski uygulamalar (4.1): herkese açık kanalların hepsini zaten üye olarak görür (istenen
davranış). Ayrılınca yine hatırlanır. Gizleme yalnız 4.2 uygulamasında görünür.

## 3. Kaydedilenler bütün cihazlarda (D.2)

Önceden "Kaydedilenler" yalnız cihazda (`ui_prefs.json`) tutuluyordu.

- Magnup hesaplarının kaydettikleri **hesabın sunucusunda** saklanır (`saved.*`, en fazla 1000).
  Sunucuda **mesajın kopyası değil, yalnız hangi mesaj olduğu** tutulur (hesap, mesaj
  numarası, tarih). Liste okunurken mesajın kendisi okunur: düzenlenen mesaj güncel görünür;
  silinen ya da artık görülemeyen mesaj "Bu mesaj silinmiş ya da artık göremiyorsun" olarak
  kalır (kaldırılabilir). Mesaj silinince ya da hesap silinince kayıt da gider.
- **Şifreli özel mesajlar sunucuya hiç gitmez** (numarası bile): sunucu bunları reddeder,
  uygulama yalnız cihazda tutar ve "Yalnız bu cihazda" yazar. **IRC mesajları** da yalnız cihazda.
- **İlk eşitleme:** 4.2 uygulaması bir hesap için ilk kez bağlandığında cihazdaki eski kayıtları
  (kaydetme tarihiyle) sunucuya gönderir, sonra sunucunun listesini kullanır. Başka bir cihazda
  kaldırılan kayıt buradan da kalkar.
- **Yalnız bu cihazda tut:** Kaydedilenler penceresinde "Bütün cihazlarımda sakla" anahtarı.
  Kapatınca sorulur: sunucudaki kayıtlar silinsin mi, kalsın mı? Cihazdaki liste her durumda
  kalır. Yeniden açınca cihazdaki liste sunucuya gönderilip birleştirilir.

## 4. Medya ve dosyalar (D.3)

Kanalın ya da özel konuşmanın üst menüsünde ve kanalın sağ tık menüsünde **Medya ve
dosyalar**: üç sekme (Medya: resim ve video ızgarası; Dosyalar; Bağlantılar), en yeniden eskiye,
kaydırdıkça sayfa sayfa (`media.list`, sayfa başına 30 mesaj).

- İzin: konuşmanın geçmişini okuyabilen listeleyebilir (`msg.history` ile aynı kural); kanalda
  olmayan `not_member` alır.
- Sesli mesajlar Dosyalar'da yer almaz. Silinen mesajlar listelenmez; süreli mesajlar ve saklama
  süresi zaten mesajları sildiği için kendiliğinden düşer.
- **Uçtan uca şifreli özel mesajlar:** sunucuda dosyaları yalnız şifreli veri, metinleri hiç
  yok; sunucu bunları listelemez. Uygulama, şifreli konuşmada **bu cihazda açılmış** (yüklenmiş
  ve çözülmüş) mesajların dosyalarını ve bağlantılarını ekler ve bunu pencerenin üstünde yazar
  ("Şifreli mesajlar sunucuda okunamaz: onlardan yalnız bu cihazda açılmış olanlar
  listelenir."). Şifreli resimler cihazda çözülerek gösterilir.

## 5. Etkinliği takvime ekle (D.4)

Etkinlik kartında **Takvime ekle** düğmesi (geçmiş ve iptal edilmiş etkinliklerde yok).

- **Masaüstü:** `.ics` dosyası (RFC 5545) İndirilenler klasörüne kaydedilir; açınca takvim
  uygulaması ekler.
- **Web:** `.ics` dosyası indirilir.
- **Android:** takvim uygulamasının "yeni etkinlik" ekranı doldurulmuş olarak açılır
  (`ACTION_INSERT`, `CalendarContract`); takvim uygulaması yoksa `.ics` dosyası kaydedilir.
- Dosyada: başlık, açıklama, başlangıç ve bitiş (bitiş yoksa 2 saat), yer (`#kanal · sunucu`),
  düzenleyen, iptal durumu. UID `magnup-event-<numara>@<sunucu>`: aynı etkinliği yeniden içe
  aktarmak aynı takvim kaydını günceller.

## 6. Neler yeni (D.5)

Yeni sürümün ilk açılışında bir kez **"Magnup 4.2 ile gelenler"** penceresi: kısa maddeler
(uygulamanın içinde, her sürüm için küçük bir liste, Türkçe ve İngilizce) ve blog yazısına
bağlantı. Ayarlar → Hakkında → **Neler yeni** ile yeniden açılır.

- Yeni kurulumda gösterilmez (ilk kurulumda karşılama sihirbazı var).
- Aynı sürüm ailesinde (4.2.0 → 4.2.1) yeniden gösterilmez.
- Blog adresi: `https://magnup.com/blog/magnup-4-2` (Türkçe) ve
  `https://magnup.com/en/blog/magnup-4-2` (İngilizce). **Blog yazısının dosya adı buna uymalı:**
  `site/blog/AAAA-AA-GG-magnup-4-2.tr.md` ve `.en.md`.
- Maddeler `app/lib/ui/whats_new.dart` içinde; yeni sürümde oraya bir liste eklenir.

## 7. Tema sistemi izler (D.6)

Ayarlar → Görünüm → **Sistemin gece / gündüz ayarını izle**. Açıkken iki yer tutulur: gündüz
teması ve gece teması (varsayılan Gündüz ve Gece). Galeriden açık bir tema seçmek gündüz yerini,
koyu bir tema seçmek gece yerini değiştirir; ekranda sistemin o anki ayarına uyan gösterilir.
Sistem ayarı değişince tema hemen değişir (Linux, Windows, Android, web).

## 8. Yazı boyutu ve ekran okuyucu (D.7)

- **Yazı boyutu** %85–%160 (önceden %85–%130). Uygulamanın ayarı artık **cihazın yazı boyutu
  ayarının üstüne** eklenir (önceden cihazın erişilebilirlik ayarını yok sayıyordu); toplam en
  fazla 2 kat.
- **Ekran okuyucu:** etiketsiz simge düğmelerine etiket (kapat, geri, kaldır, oynat/duraklat;
  yeni düğmelerin hepsi etiketli). Kanal satırı tek seferde okunur: "#genel, 3 okunmamış, senden
  bahsedildi, sessiz, gizli". Bağlantı şeridi canlı bölge. Medya ızgarasındaki resimler dosya
  adı, gönderen ve tarihle okunur. Yazı boyutu kaydırıcısı değeri "yüzde 120" diye okur.

## Dosyalar

- Sunucu: `crates/magnupd/src/api_channels.rs` (otomatik üyelik, `channel.hide`, `ready.stats`),
  `api_saved.rs` (`saved.*`), `api_media.rs` (`media.list`), `db.rs` (şema 35), `lib.rs`
  (`ServerInfo.created`, `features`), `api.rs` ve `api_roles.rs` (bağlantılar).
- Çekirdek: `crates/magnup-core/src/magnup.rs` (DNS, bağlantı, TLS bilgisi, hata türleri,
  `client.connected`).
- Uygulama: `app/lib/core/magnup_v42.dart` (bağlantı kaydı, gizleme, kaydedilenler, medya),
  `app/lib/core/ics.dart`, `app/lib/ui/conn_banner.dart`, `media_tab.dart`, `whats_new.dart`;
  değişenler `magnup_sidebar.dart`, `saved_messages.dart`, `chat_view.dart`, `events_ui.dart`,
  `theme_page.dart`, `main.dart`, `native_web.dart` (web'de bağlantı kaydı), Android
  `MainActivity.kt` (`calendar.insert`).
- Testler: `crates/magnupd/tests/server.rs`
  (`public_channels_hiding_saved_messages_media_and_stats`), `db.rs` (`upgrade_from_34_to_35`),
  `api_media.rs` (bağlantı ayıklama), `magnup.rs` (TLS adları, DNS/ret ayrımı),
  `app/test/features_42_test.dart`.

## Gerçek cihazda denenmesi gerekenler

- Android: "Takvime ekle"nin takvim uygulamasını açması; uzun basmayla kanal menüsü; sistem
  temasının gece/gündüz geçişinde değişmesi; TalkBack ile kanal satırı ve bağlantı şeridi.
- Windows ve Linux: `.ics` dosyasının İndirilenler'e kaydedilip takvimde açılması; sistem teması.
- Web: bağlantı kaydındaki tarayıcı satırları; `.ics` indirme.
- Gerçek sunucuda: süresi dolmuş/kendinden imzalı sertifikada "sertifikaya güvenilmiyor"
  satırı; yanlış adreste "adres bulunamadı".
