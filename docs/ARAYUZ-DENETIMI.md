# Arayüz denetimi (4.2.1)

4.2.0 çıktıktan sonra gelen arama kartında yanıt düğmesinin telefonda görünmediği bulundu
(sabit 420 dp genişlikte bir kart). Bu, tek bir ekranın değil yöntemin sorunuydu: ekranlar
geliştirici bilgisayarının ekranında, %100 yazı boyutunda denetleniyordu. Bu belge bütün
uygulamanın arayüz denetimini, bulunanları, yapılan düzeltmeleri ve bundan sonra her
değişiklikte kendiliğinden çalışan **ekran taramasını** anlatır.

Arama kartı ve arama denetimleri (`voice_ui.dart` içindeki `CallLayer`) ayrı bir işte ele
alındı; bu denetimin kapsamı dışındadır.

## 1. Yöntem

1. **Kaynak tarama:** sabit genişlik ve yükseklikler (`width: 420`, `height: 56`), içinde
   `Flexible`/`Expanded` olmayan metinli `Row`'lar, kaydırılamayan pencereler, sabit genişlikli
   bildirim (snack bar) çubukları, menü satırları, simge düğmelerinin etiketleri.
2. **Otomatik ekran taraması** (aşağıda §4): her ana ekran ve pencere sahte verilerle, aşağıdaki
   bütün durumlarda kurulur; taşma, istisna, ekran dışında ya da üstü örtülü kalan ana düğme
   hata sayılır. Bulunan her hata düzeltildi, tarama yeşile dönene kadar.
3. **Ekran okuyucu denetimi:** Flutter'ın `labeledTapTargetGuideline` kuralı ana ekranlarda
   telefonda ve masaüstünde (§4.3).

Denenen durumlar:

| Boyut | Ne için |
|---|---|
| 320×568 | en küçük telefonlar (eski iPhone SE boyu, küçük Android) |
| 360×640 | yaygın küçük Android |
| 360×640, klavye açık (290 px) | yazarken |
| 640×360 | yan çevrilmiş telefon (çentik payıyla) |
| 800×1280 | tablet |
| 1280×800 | masaüstü (Linux platformu olarak) |

Yazı boyutu: %100, %160 (uygulamanın en büyük ayarı) ve %200 (cihazın ayarıyla birlikte
uygulamanın izin verdiği en büyük değer; `main.dart` 2,0'da keser). Dil: Türkçe, İngilizce ve
sağdan sola yazılan, İngilizceden yaklaşık %40 uzun sahte dil (`test/l10n_pseudo.dart`).

## 2. Bulunanlar ve düzeltmeler (ekran ekran)

### Sohbet penceresi (`chat_view.dart`)
- **Başlık sabit 56/68 px yükseklikteydi**: büyük yazıda ad ve alt satır kesiliyordu. Artık en az
  bu yükseklik, gerekirse uzar.
- **Yan çevrilmiş telefonda (640×360) %100 yazıda bile pencere taşıyordu**; klavye açılınca
  daha da kötü. Pencere artık en az bir yükseklikte kurulur, yer yetmezse bütünüyle kayar
  (`MinHeightScroll`); odaklanan yazı kutusu yine görünür yere kaydırılır. Başlığın altındaki
  şeritler (bağlantı, konu, arama, sunucu özeti; konum ve şifreleme uyarıları) ekranın en çok
  %35 / %25'ini kaplar, fazlası kendi içinde kayar: mesajlar her zaman görünür kalır.
- **Gönder düğmesi telefonda 44×44 px idi ve adı yoktu** (ekran okuyucu "düğme" diyordu): 48×48
  ve "Gönder" / "Sesli mesaj kaydet" adıyla. Masaüstündeki gönder düğmesine de ad verildi.
  Bağlı değilken masaüstündeki mikrofon düğmesi etkin görünüyordu; artık soluk ve devre dışı.
- **Küçük telefonda (genişlik < 400) başlıktaki düğmeler adı eziyordu** (özel sohbette menü,
  sesli ara, görüntülü ara, ara, zil, ⋮ → ada ~0 px kalıyordu). Arama ve görüntülü arama bu
  ekranlarda ⋮ menüsüne taşındı. Başlık düğmeleri telefonda artık tam 48 px (önce sıkışık 40 px).
- Şifreleme kilidi ve kaybolan mesaj sayacı dar ekranlarda (ve büyük yazıda) adın altına iner;
  kilit simgeleri en az 44 px dokunma alanıyla (önce 25×23 px).
- Biçim araç çubuğu (masaüstü/tablet) dar pencerede taşıyordu: yana kayar.
- Yazı kutusunun ipucu metni tek satır (uzun dillerde iki üç satıra bölünüp kutuyu büyütüyordu).
- Sunucu penceresinin özet kartında bilgiler ve düğmeler dar ekranda alt alta geçer.
- Pencere menüsündeki satırlarda metin artık kısalır (büyük yazıda menü taşıyordu).

### Bağlantı şeridi (4.2, `conn_banner.dart`)
- Telefonda **"Şimdi dene" düğmesi ekranın dışında kalıyordu** (%160 ve üstü, ya da uzun dil).
  Dar ekranda ve büyük yazıda düğmeler metnin altına iner.

### Kenar çubuğu / kanal listesi (`buffer_list.dart`, `magnup_sidebar.dart`)
- Sunucu kartı sabit 64 px yükseklikteydi: büyük yazıda ad ve durum taşıyordu. Alt bilgi satırı
  (bağlantı türü, ping) taşıyordu.
- Kanal satırında sağ tık/uzun basma için konan hareket algılayıcısı ekran okuyucuya **adsız,
  hiçbir şey yapmayan bir "dokun" düğmesi** olarak görünüyordu. Kaldırıldı; kanalın menüsü
  ekran okuyucuda kanal satırının "uzun bas" eylemiyle açılır.
- Sunucu menüsü satırları büyük yazıda taşıyordu.

### Ana sayfa düzeni (`home_page.dart`)
- 800–1100 px genişlikte arama ya da konu (thread) açılınca sohbete ~90 px kalıyordu: bu
  durumda kanal listesi yer açar.

### Sunucu sayfaları (`magnup_pages.dart`, `games_ui.dart`, `inbox_ui.dart`)
- Sayfa başlığı sabit yükseklikteydi; boş sayfa ekranı kaymıyordu (yan çevrilmiş telefonda taştı).
- Oyun salonu tanıtım kartı sabit yükseklikteydi, istatistikler ve "Masa aç" taşıyordu.
- **Oyunlar sayfası yüklenirken çıkılınca uygulama hata veriyordu** (kaldırılmış bir ekranın
  bağlamı kullanılıyordu; yavaş ağda gerçek bir çökme). Düzeltildi.
- Gelen kutusu sekmeleri büyük yazıda taşıyordu; sekmeler ekran okuyucuya "seçili düğme" olarak
  bildirilir.

### Ayarlar, görünüm, profil, tema düzenleyici
- Ayarlar telefonda iki yanda 36 px boşlukla açılıyordu (320 px ekranda içerik 248 px):
  telefonda 12 px. Kısayollar listesinde tuş kutusu **ListTile'ın bütün genişliğini yiyip
  sayfayı bozuyordu** (320 px'te %160): tuş ve açıklama yan yana, sığmazsa alt alta. Masaüstündeki
  bölüm listesi büyük yazıda taşıyordu.
- Yazı tipi kartları, profil resmi düğmeleri taşıyordu.
- **Tema düzenleyici telefonda kullanılamıyordu**: denetimler ve önizleme yan yana iki dar sütundu,
  üst çubuktaki "Vazgeç" ve "Kaydet ve uygula" geri düğmesinin üstüne biniyordu. Telefonda tek
  sütun (önce denetimler, sonra önizleme); geri düğmesi vazgeçer, ✓ düğmesi kaydeder. Bölümlü
  seçiciler (koyu/açık/siyah) dar ekranda yana kayar.

### Karşılama (ilk açılış)
- Alt çubukta "Atla" ve "Devam" büyük yazıda taşıyordu; adım çubuğundaki ad kısalır.

### Pencereler
Genel düzeltmeler:
- **Pencere kenar boşlukları** Flutter'ın varsayılanı olan 40 px'ten 16 px'e indi: 320 px'lik
  telefonda pencereler 240 px'e sıkışıyordu.
- **İçeriği kaymayan pencereler** (yaklaşık 50 tane: hesap, iki adımlı doğrulama, Magnup sunucusu
  ekle/düzenle, sunucu türü seçimi, yok sayılanlar, operatör girişi, renk seçici, tema paylaş/içe
  aktar, rol seç, engelle, kanal sil, şifreleme kurulumu/kilit açma, Neler yeni, kurallar, şikâyet,
  anket, etkinlik, kanal aç, kaybolan mesajlar, passkey'ler, radyo istasyonları, hazır metinler…)
  büyük yazıda, küçük telefonda ya da klavye açıkken taşıyordu: başlık ve içerik birlikte kayar,
  düğmeler sabit kalır.
- **Büyük pencereler** (kanal listesi, kanal ayarları IRC/Magnup, sunucu ayarları, IRC sunucusu,
  masa aç, kaydedilenler) yer yetmezse bütünüyle kayar; kaydedilenler telefonda neredeyse tam
  ekran, açıklama ve ayar listeyle birlikte kayar.
- **Bildirim (snack bar) çubukları** 360/380 px sabit genişlikteydi; 320 px telefonda Flutter
  bunu hata sayar. Artık sığmıyorsa ekran genişliğinde.

Pencereye özel:
- **Toplu silme penceresi her açılışta hata veriyordu** (`initState` içinde bağlam okunuyordu;
  hata ayıklama derlemesinde kırmızı ekran). Düzeltildi. "saat"/"mesaj" birimleri Türkçe sabit
  yazılmıştı; artık dile göre.
- Sunucu ayarları → Roller telefonda kullanılamıyordu (260 px'lik liste ve ayrıntı yan yana):
  telefonda önce liste, rol seçilince ayrıntı ve "Roller" geri düğmesi.
- Hızlı geçiş (Ctrl+K) klavyenin altında kalıyordu; artık klavyeden ve ekran kenarından uzak,
  liste sığacak kadar kısalır. Klavye ipuçları yalnız klavyesi olan ekranlarda.
- Etkinlik: tekrar seçimi ve aralık telefonda alt alta; açılır listeler uzun seçenekte taşmaz.
- Masa aç: alttaki düğmeler sığmazsa alt alta; kısa ekranda başlık resmi alçalır.
- Sonra gönder (zaman seçimi), anket süresi, klasöre ekle, IRC sunucusu düğmeleri, Magnup
  profilindeki etiketler ve "Davet et", bildirim paneli başlığı ve boş durumu: taşmalar giderildi.
- Kanal şifrelemesi bilgisi (4.2): üye satırındaki "Güvenlik numarası" yazılı düğmesi telefonda
  satırın bütün genişliğini yiyordu; adlı bir simge düğmesi oldu.
- Üye menüsü satırları telefonda 40 px idi: telefonda 48 px.

### Mesajlar
- Anketin alt satırı (oy sayısı, kalan süre, "Oyu geri al") dar ekranda taşıyordu.
- Kaybolan mesaj sayacı küçük alanda kısalır.

### Forum ve telsiz kanalları
- Forum başlığında arama, sıralama ve "Yeni gönderi" telefonda sığmıyordu: telefonda sıralama ve
  yeni gönderi adlı simge düğmeleri.
- Telsiz kanalı yan çevrilmiş telefonda ve büyük yazıda taşıyordu: kayar; boş durum kayar.

### Kullanıcı deneyimi
- **Çift dokunmaya karşı:** istek gönderen ve kendini kapatmayan pencere düğmeleri (iki adımlı
  doğrulamayı açma, radyo istasyonlarını kaydetme, hazır metin ekleme/kaydetme) iki kez basılınca
  isteği iki kez gönderiyordu (iki aynı hazır metin). Bunlar için `AsyncFilledButton`: iş
  sürerken devre dışı ve dönen simgeli. Önce pencereyi kapatıp sonra işi yapan düğmeler zaten
  güvenli (kapanan pencere dokunuşları almaz).
- **Geri tuşu (Android):** konu ve arama tam ekranken geri tuşu onları kapatır (önceden de böyleydi);
  tema düzenleyicide geri tuşu değişiklikleri geri alır; çekmeceler geri tuşuyla kapanır.
- **Yıkıcı işlemler** (sunucuyu kaldır, konuşmayı sil, mesaj sil, kanal sil, engelle, toplu silme,
  şifreleme anahtarını yenile) zaten onay soruyordu; denetlendi.
- **Ekran okuyucu:** etiketsiz gönder/kayıt düğmesi ve kanal satırlarındaki adsız "dokun" düğümü
  giderildi; uygulamadaki bütün `IconButton`'ların adı (ipucu) olduğu denetlendi.

## 3. Gerçek cihazda bakılması gerekenler

Otomatik tarama yerleşimi denetler; şunlar cihazda denenmeli:
- Android'de klavye açılıp kapanırken sohbet penceresinin kayması (gerçek klavye yüksekliği ve
  animasyonu), yan çevrilmiş telefonda yazarken.
- TalkBack ile kanal satırının "uzun bas" eylemiyle kanal menüsünün açılması; gönder düğmesinin
  okunması.
- Çentikli/delikli ekranlarda yan çevrilmiş telefon (güvenli alan).
- Windows/Linux masaüstünde %200 sistem ölçeği (yüksek DPI) ile pencereler.
- Gelen arama kartı (ayrı işte düzeltildi) — bu taramaya eklenebilir.

## 4. Ekran taraması: nasıl çalışır

### 4.1 Dosyalar
- `app/test/ui_sweep/harness.dart`: boyutlar, yazı boyutları, diller, sahte sunucu verisi
  (`fakeMagnup`, `fakeAt`, `fakeRich`: her türlü mesaj ve şifreli kanal, `fakeIrc`, `fakeEmpty`)
  ve denetim.
- `app/test/ui_sweep_test.dart`: ana ekranlar (kanal, yazı yazılmış kanal, her türlü mesaj,
  özel sohbet, sunucu penceresi, bağlantı koptu şeridi, arama açık, forum, telsiz, IRC, sunucu
  yok, telefonda açık çekmece, sunucu sayfaları: ana sayfa, gelen kutusu, etkinlikler, oyunlar,
  radyo, duyurular, kurallar; karşılama, ayarların 8 bölümü, görünüm, tema düzenleyici, profil,
  sunucu keşfet) ve destek merkezi: konuşma listesi, konuşma, yönetim menüsü ve sekiz bölümü
  (üyeler, ekipler, kanallar, hazır yanıtlar, kurallar, mesai ve SLA, anket, raporlar). Örnek
  verisi `app/test/support_fixture.dart`.
- `app/test/ui_sweep_games_test.dart`: aramalar (gelen, görüntülü, yanıtlanıyor, giden), görüşme,
  ses odası, sahne; 12 oyunun masası (bekleme, başlangıç, ortası, el sonu, bitti), oyun sonu
  perdesi ve masa sohbeti. Masalar gerçek sunucunun ürettiği durumlardır
  (`app/test/fixtures/game_tables.json`). Bir oyunun görünümü (`view`) değişince yeniden üretilir:
  `cargo test -p magnupd --lib games_for_the_app -- --ignored`.
- `app/test/ui_sweep_dialogs_test.dart`: 47 pencere ve menü (sunucu ekleme/düzenleme, Neler yeni,
  kaydedilenler, medya, kanal listesi ve ayarları, kanal aç, etkinlik, anket, zamanlanmış ve sonra
  gönder, forum, şikâyet, kurallar, yok sayılanlar, hesap, 2FA kodu, hızlı geçiş, whois, Magnup
  profili, rol, engelle, kaybolan mesajlar, passkey'ler, toplu silme, radyo, klasör, sunucu
  ayarları, sunucu turu, hazır metinler, renk/tema, karşılama, operatör, şifreleme pencereleri,
  kanal şifrelemesi açma ve bilgisi, masa aç, bildirimler, üye menüsü).
- `app/test/ui_a11y_test.dart`: ekran okuyucu denetimi.

### 4.2 Her durumda denenen
- Hiçbir taşma (`RenderFlex overflowed`) ya da istisna olmayacak; aynı kurulumdaki bütün hatalar
  toplanır ve kaynak dosya:satırıyla yazılır.
- Pencerelerin kendi düğmeleri ve her durumun ana düğmeleri (gönder/kayıt, geri, kapat, Şimdi dene)
  ekranda, üstü örtülmemiş ve telefonda en az 48×48 olacak. Kaydırarak ulaşılabilen düğme sayılır
  (tarama kişinin kaydıracağı gibi kaydırır).
- Belirtilen metinler (sohbet başlığındaki ad) en az 40 px genişlikte görünür kalacak; düğmeler
  adı ezmeyecek.
- Açılması gereken pencere gerçekten açılacak.

Pencerelerin çoğu telefon boylarında en büyük yazıda ve masaüstünde denenir; en çok
kullanılanlar ve bütün ana ekranlar her boyut × yazı boyutu × dilde. Bir ekran durumu tek test
içinde döngüyle kurulur; bütün tarama tek çekirdekte birkaç dakika sürer ve CI'da
`flutter test` ile kendiliğinden çalışır.

### 4.3 Ekran okuyucu
`ui_a11y_test.dart` kanal, özel sohbet, sunucu penceresi, bağlantı şeridi, sunucu sayfaları ve
IRC ekranlarında, 360×640 ve 1280×800'de, dokunulabilen her şeyin bir adı olduğunu denetler.

### 4.4 Çalıştırma
```
cd app
flutter test test/ui_sweep_test.dart test/ui_sweep_dialogs_test.dart test/ui_a11y_test.dart
```
Bir sorun ayrıntısıyla görmek için:
```
SWEEP_REPORT=/tmp/rapor.txt SWEEP_DUMP=/tmp/ayrinti.txt flutter test test/ui_sweep_dialogs_test.dart
```
`SWEEP_REPORT` her sorunu bir satıra (ekran · boyut · yazı boyutu · dil: sorun [dosya:satır]),
`SWEEP_DUMP` Flutter'ın hata metnini bütünüyle yazar.

Ekranlara gözle bakmak için (denetim yapmaz, her durumun resmini çeker: masaüstü koyu ve açık
tema, telefon; Türkçe):
```
SWEEP_SHOTS=/tmp/ekranlar flutter test test/ui_sweep_test.dart
SWEEP_SHOTS=/tmp/pencereler flutter test test/ui_sweep_dialogs_test.dart
SWEEP_SHOTS=/tmp/oyunlar flutter test test/ui_sweep_games_test.dart    # yan çevrilmiş telefon da
```
Tarama taşmayı ve ulaşılamayan düğmeyi bulur, çirkin olanı bulamaz: arayüze dokunan her işte
değişen ekranların resmine de bakılır. Testte yüklenmeyen yazı tipleri (Inter, JetBrains Mono,
emoji) resimde dolu kutu görünür; gerçek hata değildir.

### 4.5 Yeni ekran eklerken
Yeni bir ekran ya da pencere `ui_sweep_test.dart` / `ui_sweep_dialogs_test.dart` listesine bir
satırla eklenir (`SweepCase` ya da `d(...)`); ana düğmeleri `actions` ile verilir. Yeni ekranı
yazarken:
- metinli `Row` içinde metin `Flexible`/`Expanded`; düğme dizileri sığmayabilecekse `Wrap` ya da
  `OverflowBar`;
- sabit `height` yerine `BoxConstraints(minHeight: …)`;
- içeriği uzayabilen `AlertDialog` için `scrollable: true`; başlıklı, sekmeli büyük pencerelerde
  `MinHeightScroll`;
- sabit genişlikli snack bar için `snackWidth(context, …)`;
- istek gönderen ve açık kalan pencere düğmesi için `AsyncFilledButton`;
- yalnız simgeli her düğmeye `tooltip`.

## 5. Ekranların elden geçirilmesi (2026-12-25, 5.0)
Bütün ekranların ve pencerelerin resimlerine tek tek bakıldı. Düzeltilenler:
- **Renkler:** Flutter'ın turuncudan kendi türettiği kahverengi tonlar (seçili satır, onay kutusu,
  çip, alt pencere) temanın kendi renkleriyle değişti; açık ve koyu temada aynı düzen.
- **Destek merkezi** yeniden tasarlandı: bkz. `docs/OMNICHANNEL.md` §17 "Ekranların yeniden tasarımı".
- **Telefon:** şifreli kanalın başlığı üç satıra bölünmüyor; ayarlarda seçili bölümün düğmesi
  görünür alana kayıyor; radyo istasyonunun adresi kendi satırında.
- **Pencereler:** sunucu ekleme seçenekleri alt alta, tam genişlikte; toplu silmede "100 mesaj"
  boşluklu; ankette süre gerçek bir form alanı; iki adımlı giriş kodunda ve hazır metinlerin
  köşelerinde boşluk/taşma; bildirimlerde "Tümü okundu" ve profilde "Oyuna çağır" sağda.
- **Ayarlar:** kısayollar ve şifreleme kartı tam genişlikte; yazı tipi kartında ad kesilmiyor.

### 5.1 Görüşmeler ve oyun masaları
Tarama ilk kez bunlarda çalıştırıldı ve 1472 sorun buldu (çoğu aynı birkaç nedenden). Düzeltilenler:
- **Yan çevrilmiş telefonda görüşme** bütün ekranı kaplar (`VoiceRoomPanel.fillsScreen`); eskiden
  uygulamanın çubuklarından ince bir şerit kalıyordu. "Sohbeti göster" ile yalnız düğmeler kalır.
  Alttaki sayfa kurulu kalır, yazılmakta olan metin kaybolmaz.
- **Ses odası:** telefonda "Ayrıl" düğmesi kenardan taşıyordu; çok kişilik odada kişiler panelin
  içinde kayar; uzun adlar kısalır; klavye açıkken yalnız düğmeler. Düğmeler 48 px.
- **Oyun sonu perdesi** yan çevrilmiş telefonda taşıyor, "Rövanş" ve "Masadan çık" görünmüyordu:
  sonuç solda, düğmeler sağda. Dik telefonda düğmeler hep görünür, puanlar kayar.
- **El sonu puanları** (pişti, batak, King): "Devam" her boyutta görünür; King'deki boş "El" sütunu
  kalktı. Piştide toplanan kartlar destenin ve elin altında kalmaz.
- **Masa:** üst ve alt çubuktaki düğmeler sağ uçta; alçak ekranda bekleme odası resimsiz ve
  "Oyunu başlat" görünür; zar, taş kağıt makas, bilgi yarışması, okey ve 101 küçük ve yan ekranda
  sığar. Klavye masayı sıkıştırmaz.
- **Karar:** masadaki yazılar en çok 1,3 kat büyür (dik telefonda 1,2; yan telefonda 1,1), çünkü
  tahta yerini kaybediyor. Masa sohbeti, kurallar ve pencereler tam büyür.
- **Türkçe büyük harf:** başlıklarda "i" artık "İ" olur ("BİLİM", eskiden "BILIM"): `upperCase()`
  (`l10n.dart`). Kodda kalmış Türkçe sözler ("izleyici", "oynuyor…", "ceza") çevirilere taşındı.
