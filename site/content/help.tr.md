# Yardım merkezi

Magnup'ı kullanırken aklına takılanların cevapları. Sunucu kuruyorsan [sunucu rehberine](/self-hosting),
geliştiriciysen [protokol belgesine](/protocol) bak. Burada bulamadığın bir şey için
{{c:email_general}} adresine yazabilir ya da [GitHub'da]({{c:github}}/issues) bir kayıt açabilirsin.

## Başlarken

### Magnup nasıl çalışır?

Magnup'ta tek bir merkez yoktur. Her topluluğun kendi **sunucusu** vardır; uygulama bir ya da
birden çok sunucuya bağlanır. Hesabın, bağlandığın sunucuda açılır: iki ayrı sunucuda iki ayrı
hesabın olur. Hepsi aynı pencerede, sol taraftaki sunucu listesinde görünür.

### Uygulamayı nereden indiririm?

- **Linux:** [indirme bölümünden](/#download) .deb paketi (Ubuntu, Debian, Linux Mint, Pop!_OS).
- **Android:** indirme bölümünden APK (Android 8 ve üstü). Google Play'e yakında geliyor.
- **Windows:** Microsoft Store'a geliyor. O zamana kadar tarayıcıdan kullanabilirsin.
- **Tarayıcı:** kurulum gerekmez, [app.magnup.com](https://app.magnup.com) adresini aç. Her Magnup
  sunucusu web uygulamasını kendi adresinde de sunar.

### Bir sunucuya nasıl katılırım?

1. Uygulamada **Sunucu ekle** düğmesine bas.
2. Sunucunun adresini yaz (ör. `chat.magnup.com`) ya da **Sunucu keşfet** ile herkese açık
   sunuculardan birini seç.
3. Hesabın yoksa **Kayıt ol**: kullanıcı adı, e-posta ve parola. Sunucu yalnızca davetle kayıt
   alıyorsa sunucu sahibinden aldığın **Davet kodu**nu da yaz.
4. E-postana gelen doğrulama kodunu gir.

Bir davet bağlantısı aldıysan bağlantıyı açman yeterli: sunucunun web uygulaması davet koduyla açılır.

### Doğrulama e-postası gelmedi

- Önereceğimiz ilk şey **gereksiz (spam) klasörüne** bakmak.
- Bazı e-posta sağlayıcıları ilk e-postayı birkaç dakika bekletir. Sunucu bu durumda gönderimi 1, 3,
  6 ve 10 dakika sonra kendisi yeniden dener; birkaç dakika beklemek çoğu zaman yeter.
- Hâlâ gelmediyse giriş ekranında e-posta adresinle giriş yapmayı dene; yeni bir kod gönderilir.
- Sunucu e-postasız çalışıyorsa hesabını sunucunun yöneticisi onaylar.

### Parolamı unuttum

Giriş ekranında **Parolamı unuttum**'a bas; e-postana bir sıfırlama kodu gelir. Uçtan uca
şifrelemeyi açtıysan parolanı sıfırlamak şifreli mesajlarını etkilemez: onları **kurtarma şifren**
açar.

## Mesajlaşma

### Kanallar ve özel mesajlar

Kanallar herkesin görebildiği (ya da rolüne göre açılan) sohbet odalarıdır; özel mesajlar iki kişi
arasındadır. Bir mesaja uzun basarak (masaüstünde sağ tıklayarak) cevap verebilir, tepki ekleyebilir,
düzenleyebilir, sabitleyebilir, konuşma dizisi başlatabilir ya da şikâyet edebilirsin.

### Kanalları gizlemek ve kanallara göz atmak

Sunucudaki herkese açık kanalların hepsi listende kendiliğinden görünür, yeni açılanlar da. İstemediğin
bir kanalın menüsünden **Kanalı gizle** dersin; kanal listenin altındaki **Gizlenen kanallar** bölümüne
iner ve yalnız adın geçince haber verir. **Kanalı sessize al** bildirimleri kapatır. Bütün kanalları
görmek ve kapalı kanallara katılmak için kenar çubuğundaki **Kanallara göz at** düğmesini kullan.
Telefonda kanalın menüsü uzun basınca açılır.

### Kaydedilenler

Bir mesajı kaydetmek için mesajın menüsündeki yer imini kullan. Kaydettiklerin **Bütün cihazlarımda sakla**
açıkken bütün cihazlarında görünür; kapatırsan yalnız o cihazda kalır. Uçtan uca şifreli mesajlar her
zaman yalnız kaydettiğin cihazda kalır.

### Medya ve dosyalar

Bir kanalın ya da özel konuşmanın başlığındaki **Medya ve dosyalar** ile orada paylaşılan resimleri,
dosyaları ve bağlantıları tek yerde görürsün.

### Etkinliği takvime eklemek

Etkinlik kartında **Takvime ekle**: masaüstünde ve tarayıcıda bir .ics dosyası iner (takvim
uygulamanla açılır), Android'de takvim uygulaması doldurulmuş olarak açılır.

### Komutlar

Mesaj kutusuna `/` yazınca komut menüsü açılır. Bazıları: `/dice` (zar), `/poll` (anket),
`/game` (oyun masası aç), `/remind` (hatırlatıcı), `/clear` (ekranı temizle), `/leave` (kanaldan
ayrıl). Sunucudaki botların komutları da aynı menüde görünür.

### Arama

Arama kutusu bütün kanallarda arar; Türkçe harfler fark etmez (ı/i, ş/s). Ctrl+K ile istediğin pencereye
hızlıca geçebilirsin.

### Gelen kutusu

Gelen kutusunda iki sekme var: **Mesajlar** (sana gelen özel mesajlar ve adının geçtiği mesajlar) ve
**Etkinlik** (cevaplar, tepkiler, etkinlik hatırlatmaları). Her satırı tek tek okundu yapabilir,
bir konuşmayı sessize alabilirsin.

### Süreli mesajlar

Özel konuşmada ya da kanalda (izin varsa) mesajların 5 dakika ile 1 hafta arasında kendiliğinden
silinmesini seçebilirsin. Süre dolunca mesaj ve dosyaları sunucudan da silinir. Karşı tarafın ekran
görüntüsü almasını engelleyemez.

## Sesli ve görüntülü görüşme

### Sesli odalar

Sesli kanala tıklamak odaya katılmak için yeterli. Kamerayı ve ekran paylaşımını alttaki düğmelerden
açarsın. Kimin konuştuğu çerçevesinden anlaşılır.

### Birebir arama

Özel konuşmanın üstündeki telefon ya da kamera düğmesiyle ararsın. Kimlerin seni arayabileceğini
**Beni kim arayabilir?** ayarından seçersin: herkes, yalnızca konuştukların ya da kimse.

### Bağlantı kalitesi ve küçük pencere

Görüşmede her kişinin yanındaki simge bağlantısının kalitesini gösterir (iyi, orta, zayıf). Telefonda
görüşmedeyken başka bir uygulamaya geçersen görüntü küçük bir pencerede devam eder.

### Sesim gitmiyor ya da yankı var

- Tarayıcıda ve telefonda mikrofon iznini verdiğinden emin ol.
- *Ayarlar → Ses* bölümünde gürültü engelleme, yankı engelleme ve otomatik ses düzeyi var. Kulaklık
  kullanıyorsan yankı engellemeyi kapatabilirsin.
- Bas-konuş kullanmak istersen aynı bölümden bir tuş seçebilirsin.

### Bağlantım kısıtlı (iş yeri, okul, otel ağı)

Magnup ses ve görüntü için önce UDP'yi dener; kapalıysa TCP'ye, o da olmazsa sunucunun içindeki
TURN aktarıcısına kendiliğinden geçer. Senin bir şey yapman gerekmez. Bağlantı zayıfsa görüntü
kalitesi otomatik düşer.

### Görüşmeler kaydediliyor mu?

Hayır. Sunucu sesi ve görüntüyü yalnızca odadakilere aktarır; çözmez, karıştırmaz, kaydetmez.
Ancak görüşmeler uçtan uca şifreli değildir; sunucuyu işleten kişiye güvenmen gerekir.

## Bildirimler

### Android

*Ayarlar → Telefon → Uygulama kapalıyken bildirim* bölümünden seçersin:

- **Otomatik:** Google servisleri varsa onlar, yoksa UnifiedPush.
- **UnifiedPush:** ntfy gibi bir dağıtıcı uygulamayla, Google olmadan.
- **Kapalı:** yalnızca uygulama açıkken.

Bildirimler **içerik taşımaz**: telefon yalnızca uyandırılır, mesajı sunucudan kendisi alır. Bildirim
gelmiyorsa telefonun pil tasarrufu ayarlarında Magnup'ın kısıtlanmadığından emin ol.

### Telefon kilitliyken arama çalmıyor

Kapalı uygulamaya arama bildirimi Google servisleri ya da UnifiedPush üzerinden gelir. Telefonun
**tam ekran bildirim** iznini verdiğinden ve pil tasarrufunun Magnup'ı kısıtlamadığından emin ol.
Kendi sunucunu işletiyorsan sunucunun bildirim ayarlarının yapılmış olması gerekir.

### Masaüstü ve Windows

*Ayarlar → Bildirimler* bölümünde masaüstü bildirimlerini, sesleri ve **Rahatsız etme** modunu
ayarlarsın. Bir kanalı ya da kişiyi tek tek sessize alabilirsin. Windows uygulaması kapalıyken
de Windows bildirim servisiyle haber verir.

## Gizlilik ve şifreleme

### Uçtan uca şifrelemeyi nasıl açarım?

*Ayarlar → Gizlilik ve veriler → Uçtan uca şifreleme → Şifrelemeyi aç*. Bir **kurtarma şifresi**
belirlersin (en az 10 karakter). Konuştuğun kişi de şifrelemeyi açtıysa özel mesajlarınız (metin,
dosya, resim, sesli mesaj) cihazınızda şifrelenir; sunucu okuyamaz.

Kurtarma şifreni **kaybetme**: yeni bir cihazda eski şifreli mesajlarını yalnızca o açar. Magnup
ve sunucu sahibi bu şifreyi bilmez, sıfırlayamaz.

### Güvenlik numarası nedir?

Konuştuğun kişinin gerçekten o olduğunu doğrulamak için. Özel konuşmadaki şifreleme göstergesine dokunup
**Güvenlik numarası**nı aç; numarayı karşındakiyle yüz yüze ya da başka bir kanaldan karşılaştır ya da
QR kodunu taratın. Eşleşiyorsa araya kimse girmemiştir.

### Kapalı bir kanalı şifrelemek

Davetle girilen bir kanalın yöneticisi kanal menüsünden **Uçtan uca şifrelemeyi aç** der. Açıldıktan
sonra kapatılamaz. Kanal başlığında kilit görünür; kilide dokununca kimlerin henüz okuyamadığını ve
üyelerle güvenlik numarası karşılaştırmayı görürsün. Yeni katılan üye yalnız katıldıktan sonraki
mesajları okur; ayrılan üye sonraki mesajları okuyamaz. Şifreli kanalda anket, zamanlanmış mesaj ve
botlar çalışmaz. Herkese açık kanallar şifrelenemez.

### Neler şifreli değil?

Herkese açık kanallar ve şifreleme açılmamış kanallar, tepkiler, okundu bilgisi, kimin kime ne zaman
yazdığı ve sesli/görüntülü görüşmeler uçtan uca şifreli değildir (bağlantı yine de şifrelidir). Ayrıntılar [şifreleme sayfasında](/encryption).

### Birini engellemek

Kişinin profil kartında **Engelle**. Engellediğin kişi sana özel mesaj yazamaz ve seni arayamaz.
Kurallara aykırı bir mesajı **Şikâyet et** ile moderatörlere bildirebilirsin.

## Hesap ve veriler

### İki adımlı giriş ve passkey

*Hesabım* ekranından **İki adımlı giriş**i açabilirsin (doğrulama uygulamasıyla). **Passkey** eklersen
parola yazmadan parmak izin, yüz tanıma ya da ekran kilidinle girersin; iki adımlı giriş açıksa kodun
yerine de kullanılır. Passkey yalnızca sunucunun kendi alan adında çalışır. Android'de, tarayıcıda ve Windows'ta (Windows Hello)
kullanılabilir.

### Verilerimi indirmek

*Hesabım → Verilerimi indir → Hazırla*. Profilin, mesajların, özel konuşmaların ve dosyaların tek bir
ZIP dosyasında hazırlanır; indirme bağlantısı 24 saat geçerlidir. Günde bir kez yapılabilir.

### Hesabımı silmek

*Hesabım → Hesabını sil*. Hesabın 7 gün sonra silinir; bu sürede giriş yaparsan silme iptal olur.
**Kanallardaki mesajlarımı da sil** seçeneğini işaretlersen kanallarda yazdıkların ve dosyaların da
silinir; işaretlemezsen mesajların "Silinmiş kullanıcı" adıyla kalır. Hesap her sunucuda ayrıdır;
silme yalnızca o sunucuyu etkiler.

### Uygulamanın dili

Uygulama cihazının dilini kullanır (Türkçe ya da İngilizce). Değiştirmek için *Ayarlar → Dil*.

### Tema ve yazı boyutu

Tema ayarlarında **Sistemin gece / gündüz ayarını izle** açıksa uygulama cihazın karanlık moduna uyar.
**Yazı boyutu** bütün uygulamadaki yazıları büyütür ya da küçültür ve cihazın kendi yazı boyutu ayarının
üstüne eklenir.

## Oyunlar

Tavla, satranç, okey, 101 okey, dama, pişti, batak ve King'in yanında XOX, taş-kâğıt-makas, zar ve
bilgi yarışması var. Bir masayı kanalda, özel konuşmada ya da sesli odada `/game` komutuyla ya da
oyun salonundan açarsın. Oyunların hakemi sunucudur; hile yapılamaz. Her oyunda ayrı bir puanın var;
bilgisayara karşı oyunlar puanını değiştirmez. Biten her oyunu hamle hamle tekrar izleyebilirsin.

## Sorun giderme

### Bağlanamıyorum

- Bağlantı yoksa pencerenin üstündeki şeritte nedeni ve yeniden denemeye kalan süre yazar. **Bağlantı
  kaydı** sunucu penceresinde adım adım ne olduğunu gösterir (IRC'deki gibi): adres bulunamadı, zaman
  aşımı, sertifika sorunu, giriş reddedildi gibi.
- Sunucunun adresini doğru yazdığından emin ol (ör. `chat.magnup.com`, başında `https://` olmadan da
  olur).
- Resmi sunucuda bir sorun olup olmadığını [durum sayfasından](/status) kontrol et.
- Başka bir sunucuysa o sunucunun sahibine sor.

### Güncelleme

Linux masaüstü uygulaması yeni sürüm çıktığında haber verir ve tek tıkla güncellenir. Android'de yeni
APK'yı indirip üstüne kurarsın; Google Play'e geldiğinde mağaza güncelleyecek. Tarayıcı uygulaması
her zaman günceldir.

### Hata bildirmek

[GitHub'da]({{c:github}}/issues) bir kayıt aç. Uygulamanın sürümünü (*Ayarlar → Hakkında*), cihazını
ve sorunun nasıl oluştuğunu yaz. Güvenlik açıklarını herkese açık yazma; {{c:email_security}}
adresine bildir.
