# Değişiklikler

Magnup'ın sürümleri: uygulama (Linux, Windows, Android, web), sunucu (`magnupd`) ve protokol (`magnup/1`).
Sitede: [magnup.com/changelog](https://magnup.com/changelog) · English: [CHANGELOG.en.md](CHANGELOG.en.md)

Biçim: her sürümde önce öne çıkanlar, sonra ayrıntılar. Kararlar `docs/kararlar/`, tur belgeleri
`docs/TUR-*.md` içinde.

## 5.4.0 — 2026-12-30

- **Yeni yönetim paneli:** uzun menü yerine dokuz bölüm, her bölümün sayfaları sekme olarak üstte. Aranan ayar, sayfa ya da kişi `Ctrl+K` ile bulunur. Genel bakış önceki dönemle karşılaştırır, sunucuda şu an ne olduğunu ve ilgilenmeniz gerekenleri gösterir. Açık ve koyu tema, telefon görünümü ve okunurluk baştan ele alındı.
- **Misafirler neyin içinde olduklarını görür:** misafirin artık bir ana sayfası var; ona açık kanallar, odalar ve masalar, yaklaşan etkinlikler ve hesap açınca açılacak kanallar bir arada. Panelde üç hazır düzey (Kısıtlı, Dengeli, Geniş) ya da tek tek izinler seçilir; yandaki önizleme misafirin göreceğini gösterir. Seçtiğiniz kanalları bütün misafirler okuyabilir. Özel kanalların adı hiç görünmez; çevrimiçi üyelerin adı yalnız siz açarsanız görünür.
- **Mikrofon izni (Android):** izin geri alınmışsa ya da yalnız bir kez verilmişse mikrofon düğmesi izni yeniden ister.
- **İki cihaz:** odaya başka bir cihazınızdan girince önceki cihaz bunu söyler ve odadan çıkar; eskiden odada görünüp susuyordu.
- **Düzeltme:** paneldeki uyarıların "Git" düğmeleri ilgili sayfayı açmıyordu.
- Güncelleme notu: misafir girişini kullanıyorsanız yeni izinler kapalı başlar.

## 5.3.2 — 2026-12-30

- **Android bildirimleri Google üzerinden:** Google servisli telefonlarda ek bir uygulama kurmadan, Magnup kapalıyken de mesaj ve arama bildirimi gelir. Bildirimde mesajın içeriği yoktur; telefon uyanır ve mesajı kendi sunucusundan alır. Kendi sunucusunu kuranlar da aynı ağ geçidini (`push.magnup.com`) kullanır; panelden kapatılabilir.
- **Düzeltme:** açık renkli temalarda konuşma ekranının düğmeleri (mikrofon, kamera, ekran, diğer) koyu alanın üstünde görünmüyordu. Artık her temada beyaz.

## 5.3.1 — 2026-12-28

- **Düzeltme (Android): yeni kurulan telefonda mikrofon çalışmıyordu.** İlk aramada görüşme, mikrofon izni penceresi açıkken bağlanıyordu; ses motoru izinsiz açılmaya çalışıp uygulama kapanana kadar susuyordu. Artık izin görüşmeden önce istenir ve yanıtı beklenir.
- İlk girişten sonra mikrofon izni bir kez sorulur; ilk arama beklemez.
- İzin verilmezse gelen arama kapanmaz: uygulama nasıl açılacağını söyler ve **Ayarları aç** düğmesi gösterir; izin verilince yanıtlanabilir.
- Uygulama arkadayken bağlanan görüşmede, uygulamaya dönülünce mikrofon hizmeti yenilenir.

## 5.3.0 — 2026-12-27

- **Oyun masasının bağlantısı:** masada oturan herkes, oyundan önce ya da oyun sırasında **Bağlantıyı paylaş** der. Hesabı olan tıklayınca hemen oturur; oyun başladıysa bilgisayarın yerine geçer, boş yer yoksa izler. Hesabı olmayan kimin çağırdığını görür, giriş yapıp ya da kayıt olup oturur; masayı açan izin verdiyse yalnız adını yazarak misafir olarak oturur. Sohbette yazılan bağlantı uygulamanın içinde açılır.
- **VIP (+):** kanalı yönetenler birine VIP işareti verir (üye menüsü ya da `/vip ad`, `/voice ad`). VIP'ler çevrimiçi listesinde yöneticilerin altında, herkesin üstünde durur ve adlarının yanında + işareti olur. İşaret izin vermez.
- **Yeni e-postalar:** kod, davet ve hesap mailleri artık tasarımlı gider. Üç tasarım var: Meraklı maskot, Gece, Sohbet. Yönetici panelde gerçek maili masaüstü ve telefon genişliğinde görüp seçer. Resimler mailin içindedir, okuma izlenmez.
- **Panelden kullanıcı düzenleme:** kullanıcı adı, görünen ad, hakkında, e-posta ve profil resmi. E-postayı yalnız sunucu sahibi değiştirir. Ad ya da adres değişince kişiye haber gider, her değişiklik denetim kaydına yazılır. Uçtan uca şifreleme kullananın kullanıcı adı değiştirilemez; eski şifreli mesajları ona bağlıdır.
- **Düzeltme:** başkasının oyun geçmişinde, sizin göremediğiniz bir kanalın adı görünebiliyordu.

## 5.2.0 — 2026-12-27

- **Misafir girişi:** hesabı olmayan biri adını yazıp tarayıcıdan girer ve yalnız ona açılan yeri görür: bir kanal, bir sesli oda ya da bir oyun masası. Üç yolu var: tek kişilik **davet** (e-postayla da gider), birden çok kişinin kullandığı **bağlantı** ve giriş ekranındaki **"Misafir olarak gir"** düğmesi. Kapalı gelir; panelde Misafirler sayfasından açılır ([docs/MISAFIR.md](docs/MISAFIR.md)).
- Misafirin neler yapabileceği panelden seçilir: yazma, konuşma, kamera, ekran, dosya, bağlantı, oyun, izleme, masa açma, eski mesajlar. Davetle gelenler ve düğmeyle girenler için ayrı ayrı.
- Çağıran ya da bir yetkili misafiri kapıda görür, içeri alır ya da geri çevirir; istediğinde çıkarır, yasaklar. Panelde "girişi kapat ve herkesi çıkar" düğmesi var.
- Misafirin adının yanında her yerde **Misafir** etiketi durur, kanalın başlığında "Misafir var" yazar. Misafir kendinden önce yazılanları, diğer kanalları, üye listesini görmez; özel mesaj ve şifreli kanallar misafire hiçbir ayarla açılmaz.
- Oyun masasına misafir çağrılabilir; misafirli masa puansızdır. Misafir hesap açarsa yazdıkları yeni hesabına geçer.
- **Düzeltme:** kamera ya da ekran paylaşma izni olmayan üyeler sesli odaya giremiyordu. Artık girer, konuşur; yalnız izni olmayan düğmeyi görmez.
- **Düzeltme:** aynı anda masa açılıp kapanırken sunucunun oyun bölümü çok seyrek de olsa kilitlenebiliyordu.
- Telefonda oyun masaları listesinde düğme artık adları sıkıştırmıyor.

## 5.1.1 — 2026-12-27

- **Ekran paylaşımı artık takılmıyor:** ekranda bir şey kıpırdamayınca az veri gider; sunucu bunu "izleyenin interneti yavaş" sanıyor ve ekran değişince paylaşımı birkaç saniye duraklatıyordu. Artık yalnız gerçekten tıkanan bir hatta duraklatır. Ayrıca yolda kaybolan tek bir paket ekranı uzun süre, bazen geri dönmemek üzere donduruyordu; artık en çok 1 saniye beklenir. Temiz ağda en uzun donma 8–10 saniyeden yaklaşık 2 saniyeye indi. Başka sekmeden dönünce görüntü 9 yerine 2 saniyede gelir, kalite gidip gelmez ([docs/MEDYA-TESTLERI.md](docs/MEDYA-TESTLERI.md) §7).
- Yazma kutusunun kalın, italik ve bağlantı düğmeleri yeniden solda, yazıyla aynı hizada.

## 5.1.0 — 2026-12-26

- **Destek'ten ekibe sor:** temsilci konuşmadan ayrılmadan bir sohbet kanalına soru yazar ("bu üründen var mı?"), isterse müşterinin gönderdiği fotoğrafı ekler; kanalda verilen yanıtlar, fotoğraflar dahil, konuşmaya iç not olarak düşer. Müşterinin adı ve numarası kanala gitmez, müşteri notları görmez. Yanıt kanalda düzeltilir ya da silinirse notta da öyle olur. Uçtan uca şifreli kanallara sorulamaz.
- **Bot ve webhook adları panelden değişiyor:** kullanıcı adı ve görünen ad; anahtar ve adres aynı kalır, eski mesajlarda da yeni ad görünür.
- Mağaza siparişlerini Destek'e bağlama belgesi ve denenmiş örnek kod: [docs/SIPARIS-ENTEGRASYONU.md](docs/SIPARIS-ENTEGRASYONU.md).

## 5.0.1 — 2026-12-26

- **Destek merkezi ve köprüler panelden açılıp kapanıyor:** yönetim panelinde Destek sayfası; çalışma alanını kimlerin açabileceği, hangi köprülerin açık olduğu ve Telegram köprüsünün anahtarı da orada. Yalnız sunucu sahibi değiştirir, sunucu birkaç saniye yeniden başlar. Panelde seçilen, `magnupd.toml` dosyasındakinin yerine geçer. Kapatınca hiçbir şey silinmez.
- Güncelleme betiği eski adlı yedek kalmamış sunucuda yarıda kalmıyor.

## 5.0 — 2026-12-26

- Destek merkezinin temeli (omnichannel, karar 0062): çalışma alanları, davetle üyelik, roller, ekipler, kanal kutuları, müşteriler, konuşmalar, iç notlar, denetim günlüğü. Varsayılan kapalı (`[support] enabled`). Ayrıntı: docs/OMNICHANNEL.md, PROTOCOL §41.
- Uygulamada **Destek** sayfası: konuşma listesi (Benim / Atanmamış / Tümü), yanıt ve iç not, `/` ile hazır yanıtlar, atama, durum, erteleme, öncelik, etiketler, müşteri kartı, davetler, okunmamış rozeti ve bildirim.
- Destek bildirimleri telefonlara ve kapalı sekmelere de gidiyor (atanan kişiye; atanmamışsa uzakta olmayan temsilcilere); dokununca konuşma açılıyor.
- Telegram ve e-posta kutuları için şifreli kanal sırları ve `magnup-omni` servisinin kullanacağı, yalnız yerelde ve jetonla açılan iç API (docs/OMNI-IC-PROTOKOL.md); yanıtların teslim durumu canlı görünüyor.
- **Telegram kanalı:** yeni `magnup-omni` servisi (sunucu paketinde); yönetim penceresinden Telegram botu eklenir, müşteriler bota yazınca konuşma Destek'e düşer, yanıtlar bota gider.
- **Site sohbet balonu:** web sitesine tek satırlık kodla eklenen sohbet düğmesi; ziyaretçiler hesapsız yazar, yanıtlar anında gider; yalnız izin verilen sitelerden çalışır, ziyaretçi iç notları ve temsilcinin kullanıcı adını görmez.
- **E-posta kanalı:** bir adrese gelen postalar konuşmaya dönüşür, yanıtlar aynı dizide gider; otomatik yanıtlar ve posta listeleri alınmaz; yalnız TLS ve genel adreslerdeki posta sunucuları.
- **WhatsApp Business, Messenger ve Instagram kanalları:** Meta'nın webhook'ları imzası doğrulanarak alınır, yanıtlar Meta üzerinden gider, WhatsApp'ın okundu bilgisi görünür; 24 saat penceresi kapandığında temsilciye açıklanır ve onaylı şablon seçtirilir.
- **Mesai saatleri ve SLA:** mesai dışında yazan müşteriye otomatik yanıt (12 saatte bir); ilk yanıt, sonraki yanıt ve çözüm süreleri (isteğe bağlı yalnız mesai saatlerinde); süresi yaklaşan konuşma turuncu, aşan kırmızı görünür ve atanan kişiye bildirilir.
- **Ekipler ve otomasyon kuralları:** ekipler uygulamadan yönetiliyor; "Ne zaman / Eğer / O zaman" kurallarıyla konuşmalar kendiliğinden ekibe gider, etiketlenir, önceliklendirilir, hazır yanıt alır ya da en az yüklü çevrimiçi temsilciye atanır; her kuralın son çalışmaları görülebilir. Kurallar birbirini tetiklemez, aynı konuşmada saatte en çok 3 kez çalışır.
- **Memnuniyet anketi:** yanıtlanmış konuşma çözülünce müşteriye aynı kanaldan bir kez 1–5 puan ve yorum sorulur (balonda düğmeler, diğer kanallarda bağlantı ya da yalnız rakamla yanıt); puan konuşmada ve listede görünür.
- **Raporlar:** konuşma hacmi, ilk yanıt ve çözüm süreleri, SLA uyumu, memnuniyet; günlük grafik, gün × saat ısı haritası, temsilci/ekip/kanal/etiket kırılımı; tarih, kanal, ekip ve temsilci süzgeçleri; CSV indirme (müşteri bilgisi olmadan).
- **Destek ekranları yeniden tasarlandı:** yönetim artık menülü tam sayfa (telefonda da), konuşma ve müşteri bilgileri daha okunur, liste ve konuşma dizüstü ekranında da yan yana; kaydedilmemiş değişiklikler uyarır.
- **Bütün ekranlar elden geçirildi** ([docs/ARAYUZ-DENETIMI.md](docs/ARAYUZ-DENETIMI.md) §5): seçili satır, onay kutusu ve çiplerdeki uyumsuz kahverengi tonlar gitti; telefonda şifreli kanalın başlığı üç satıra bölünmüyor, ayarlarda seçili bölüm görünür kalıyor; sunucu ekleme, anket, toplu silme, radyo, bildirimler ve profil pencerelerinin yerleşimi düzeltildi.
- **Görüşmeler ve oyun masaları** her ekrana sığıyor: telefon yan çevrilince görüşme bütün ekranı kaplıyor; ses odasında "Ayrıl" düğmesi telefonda taşmıyor; oyun sonunda "Rövanş", el sonunda "Devam" yan çevrilmiş telefonda da görünüyor; pişti, zar, okey, 101, satranç ve bilgi yarışması küçük ekranlarda düzgün. Büyük harfli Türkçe başlıklar "İ" ile yazılıyor.
- **Destek'e ilk adım kolaylaştı:** kanalı olmayan çalışma alanı ilk kanalı eklemeye götürür; site balonu eklenince kodu hemen gösterilir, sonradan adı, siteleri, karşılaması, rengi, köşesi ve "Magnup ile" yazısı değiştirilebilir. Kimsenin üstlenmediği yeni konuşma "Benim" listesindeyken de şeritle ve rozetle duyurulur, **Üstlen** düğmesiyle alınır; bildirime dokunmak o konuşmayı açar.
- **Destek API'si ve webhook'lar** ([docs/DESTEK-API.md](docs/DESTEK-API.md)): çalışma alanı kendi sistemlerine bağlanır. İmzalı webhook'lar (yeniden denemeli, yalnız genel https adreslerine, iç notlar olmadan), bir kez gösterilen API anahtarları (yalnız okur ya da yazar, bitiş tarihli), kendi uygulamanızı kanal olarak bağlama. Otomasyon kurallarına "Webhook çağır" ve "E-posta gönder" (yalnız üyelere) eklendi.
- **Destek'te yapay zekâ yardımcısı:** işletme kendi seçtiği OpenAI uyumlu servisi kendi anahtarıyla bağlar. Temsilciye yanıt önerisi, konuşma özeti, yazım düzeltme, nazikleştirme, kısaltma ve çeviri; kurallarda "Yapay zekâ ile ayır". E-posta adresleri ve uzun numaralar gönderilmeden silinir, iç notlar hiç gönderilmez.
- **Otomatik yanıt botu (isteğe bağlı, varsayılan kapalı):** yalnız işletmenin bilgi makalelerinden yanıt verir, otomatik olduğunu söyler; emin değilse ya da müşteri isterse temsilciye devreder.
- **Siteden görüşme:** temsilci, sitedeki ziyaretçiyi hesabı olmadan sesli ya da görüntülü arar; ziyaretçi de balondan görüşme isteyebilir. Kanal ayarından açılır; ziyaretçi temsilcinin kullanıcı adını ve adresini görmez.
- **Köprüler** ([docs/KOPRULER.md](docs/KOPRULER.md)): sunucu sahibi açarsa kullanıcılar kendi Telegram, Matrix, Slack (ve riski onaylayarak WhatsApp) hesaplarını bağlayıp sohbetlerini Magnup'tan okur ve yanıtlar; yalnız kendileri görür. Kanal yöneticileri bir kanalı kendi botlarıyla bir Discord ya da Slack kanalıyla eşler: iki taraf birbirini adıyla görür, düzenleme ve silme de gider. Varsayılan kapalı; şifreli kanal eşlenemez.
- **Kurulum:** `install.sh` artık `magnup-omni` servisini, WhatsApp yardımcısı `magnup-wa-bridge`'i ve ikisinin paylaştığı jetonu da kurar; `[support]` ve `[bridges]` bölümleri `magnupd.toml` dosyasına kapalı olarak eklenir. Programlar derlendikleri makinenin klasör yollarını taşımaz; Linux uygulaması kitaplıkları yalnız kendi klasöründen yükler.
- Destek'te yazılan taslak artık konuşmaya bağlı: başka konuşmaya geçince yarım kalan metin orada kalır.
- **Fotoğraf ve dosyalar** her kanalda iki yönde: müşterinin gönderdiği konuşmada görünür, temsilci yanıtına dosya ekler (en çok 25 MB; balondan 10 MB). Programlar reddedilir; dosyalar yalnız süresi dolan imzalı adreslerle açılır ve konuşmayla birlikte silinir.
- **Arama ve süzgeçler:** konuşmalarda kelime, müşteri ya da `#numara` ile arama; kanal, ekip, etiket, öncelik ve "beni anan notlar" süzgeçleri; süzgeç **görünüm** olarak kaydedilir ve tek dokunuşla açılır.
- **Müşteriler sayfası:** arama, bilgiler, önceki konuşmalar, düzenleme, engelleme, aynı kişinin iki kaydını birleştirme, bütün verisini indirme ve kalıcı silme.
- **Ekipçe çalışma:** kimin yazdığı görünür; bir iş arkadaşınız o arada yanıt verdiyse gönderilmeden önce sorulur; iç notta `@ad` ile anma; müşteri yazarken ve okuyunca görünür; birden çok konuşmaya toplu işlem; klavye kısayolları (`?` ile liste); durumunuz (Müsait, Meşgul, Uzakta) ve bildirim tercihleriniz.
- **Makrolar, özel alanlar, metin değişkenleri:** birkaç adım tek dokunuşla; müşteri ve konuşma için kendi alanlarınız (yazı, sayı, tarih, liste, evet/hayır); hazır yanıtlarda `{{contact.name|değerli müşterimiz}}`.
- **Kurallar:** "müşteri şu kadar dakikadır yanıt bekliyor" tetikleyicisi ve özel alan koşulları. Uzakta olanın açık konuşmaları istenirse ekibe döner.
- **Site balonu:** yazmadan önce ad ve e-posta formu (isteğe bağlı ya da zorunlu), yayımladığınız yardım konularında arama, "Genelde 10 dakika içinde yanıtlıyoruz", logo; sitenizde oturum açmış müşteri imzalı kimlikle tanınır ([docs/DESTEK-API.md](docs/DESTEK-API.md) §3).
- **Kanal erişimi ve gizlilik:** bir kanalı yalnız seçtiğiniz kişiler ve ekipler görür; çözülen konuşmalar seçtiğiniz süre sonunda kendiliğinden silinir.
- **Sunucu sahibine:** yönetim panelinde Destek sayfası; alanların kullanımı, sınırları (`[support.quota]`) ve durdurma.
- Ad soran küçük pencereler (ekip adı, sunucudan atma nedeni) kapanırken arka planda hata oluşuyordu; düzeltildi.

## 4.2.3 — 2026-12-24

- **Görüşmelerde ses, gerçek Android'de sınandı** ([docs/SES-SORUNU-4-2-3.md](docs/SES-SORUNU-4-2-3.md)): Android uygulaması artık her gönderimde gerçek bir Android emülatöründe (Android 16) Chrome'la arar ve aranır; ses iki yönde ölçülür (Telecom açık/kapalı, uygulama önde/arkada ve bildirimden yanıt, ses sunucusu yeniden başlarken). Bulunanlar: karşı taraf çok hızlı yanıtlayınca arayan "aranıyor…"da kalıyordu; Android 13 ve sonrası telefonlarda Android'in arama sistemi (Telecom) hiç devreye girmiyordu (yeni özellik adı tanınmıyordu); mikrofonu göndericiye takan adım bir kez takılırsa mikrofon görüşme boyunca kapalı kalabiliyordu (artık 4 s'de vazgeçip yeniden dener); telefonun ses aygıtı görüşme sırasında durursa (mikrofon kare vermiyor ya da gelen ses çalınmıyor) görüşme artık kendiliğinden yeni bir bağlantıyla sürer, eskiden iki taraf da sessiz kalıyordu.
- **Bağlantı tanılaması** ([docs/SES-SORUNU-4-2-3.md](docs/SES-SORUNU-4-2-3.md) §7): görüşme düğmelerindeki **⋯ → Bağlantı tanılaması** her saniye yenilenen bir rapor açar; **Kopyala** onu düz metin olarak panoya koyar. İçinde: uygulama/sunucu sürümü, bağlantının bütün durumları (ICE, DTLS ve şifre takımları, seçilen aday çifti, adayların özeti), her hattın yönü, kodeği ve paket sayıları (giden, gelen, sunucunun bildirdiği kayıp), mikrofonun durumu, Android'de Telecom ve ses kipi, son 20 sinyalleşme/ICE olayı ve son SDP'ler (adresler kısaltılmış, ICE parolası ve parmak izleri çıkarılmış). Sunucu da her katılımcı için ne aldığını sayar (STUN/DTLS/RTP paketleri SSRC ve yük türüne göre, şifresi çözülen ses/görüntü kareleri, kime ne iletildiği, DTLS ne zaman kuruldu, paketlerin geldiği adres, anlaşılan kodekler ve RED) ve bunu yeni `voice.diag` yöntemiyle yalnız o kişiye söyler (PROTOCOL §10.6; ötekiler yalnız sayı olarak, adressiz): rapor "Sunucu sizden şunları aldı: N ses paketi…" der. Sunucu günlüğüne de tek satırlık `voice:` kayıtları yazılır (bağlanınca, ayrılınca ve konuşabilen, susturulmamış birinden 30 s hiç ses gelmezse): `journalctl -u magnupd | grep voice:`. Görüşme ekranındaki uyarı artık nerede kırıldığını söyler — "Şifreli ses bağlantısı kurulamadı", mikrofon hattı göndermeye ayarlı değil, sunucu sizden ses almıyor, sunucudan ses gelmiyor — ve **Tanılama** düğmesiyle raporu açar; bu denetimler ve "mikrofonunuzun sesi karşıya gitmiyor" artık her platformda (önceden yalnız Android).
- **Bildirimler her platformda** ([docs/BILDIRIMLER-4-2-3.md](docs/BILDIRIMLER-4-2-3.md)). **Web'de başka sekmedeyken arama kaçırılıyordu:** web uygulaması sunucudan geleni 50 ms'lik bir zamanlayıcıyla işliyordu, Chrome ise arka plan sekmesinin zamanlayıcılarını dakikada bire kadar yavaşlatır; arama çoğu zaman görülmeden bitiyordu. Artık her mesaj geldiği anda işlenir. Bildirim izni sayfa açılınca değil, uygulamanın kendi şeridindeki **Aç** ile istenir (tarayıcılar tıklamasız soruyu gizliyor ya da reddediyordu; bildirim hiç çıkmıyordu). Gelen aramada sekme arkadaysa ya da pencere odakta değilse **Cevapla / Reddet** düğmeli, kalıcı bir sistem bildirimi çıkar; sekme çalar, başlığı "📞 Arama: X" ile yanıp söner, simgesinde yeşil nokta belirir; arama cevaplanınca, reddedilince, iptal edilince ya da başka cihazda cevaplanınca hepsi kalkar, cevapsızsa "Cevapsız arama" kalır. Başlıkta ve simgede okunmamış sayısı. İzin engellenmişse Ayarlar → Bildirimler → Tarayıcı bildirimleri nasıl açılacağını söyler.
- **Sekme kapalıyken de (Web Push):** tarayıcı çalıştığı sürece mesajlar ve aramalar (düğmeli) gelir; içerik yalnız o tarayıcının çözebileceği biçimde şifreli (RFC 8291), sunucu VAPID ile imzalar (RFC 8292). Sunucu: `push.vapid`, `push.register {kind: "webpush"}` (PROTOCOL §40).
- **Bildirime tıklamak** her platformda aynı yere gider: pencere/sekme öne gelir (Windows'ta tepsiden de, Linux'ta simge durumundan da), doğru sunucu, konuşma ve mesaj açılır (özel konuşma penceresi yoksa açılır); arama bildiriminde Cevapla cevaplar, Reddet pencereyi açmadan reddeder, bildirimin kendisi çalma kartını gösterir. Sekme kapalıysa uygulama o konuşmayla açılır. Uygulama içi bildirimler (köşe kutucukları, zil listesi) de mesaja gider. Ne gösterileceğine ve tıklamanın nereye gideceğine artık tek bir yer karar verir (`NotificationRouter`).
- Linux ve Windows: arama bildiriminde Cevapla / Reddet (Windows'ta gelen arama toast'ı); Windows'ta kapalı uygulamanın yerel toast'ına tıklamak uygulamayı açıp konuşmaya gider.
- Android: mesaj bildirimine dokunmak uygulama kapalıyken de tam o konuşmayı ve mesajı açar; bildirimler sunucu başına gruplanır (özetle); bir konuşma okununca bildirimleri kalkar.

## 4.2.2 — 2026-12-24

- Android: Ayarlar → Telefon'da **Android'in arama sistemini kullan** anahtarı (varsayılan açık). Bir telefonda Telecom ile ses sorunu olursa kapatılır; uygulama 4.2.1'deki gibi çalışır.
- **Ses ve görüntü kalitesi** ([docs/MEDYA-TESTLERI.md](docs/MEDYA-TESTLERI.md)): görüşmeler ilk kez gerçek tarayıcılarla (gerçek libwebrtc) ve bozuk ağ altında ölçüldü (`tools/e2e/`). **Web uygulamasında karşı tarafın sesi hiç çalmıyordu** (paketler geliyor, tarayıcı çalacak bir öğe olmadığı için duyulmuyordu; "Android'den ses gitmiyor" şikâyetinin web tarafı buydu): düzeltildi. **Yedekli ses (RED)**: her ses paketi önceki iki kareyi de taşır; %5 kayıpta dinleyicinin duyduğu "uydurma" ses %4,5'ten %0,2'ye, %10 kayıpta %8–11'den %0–0,4'e indi. Sesli görüşmede her dinleyiciye giden ~90 kbit/s boş dolgu trafiği kalktı. Susturma ve bas-konuş bırakılınca son hecenin vızıltıya dönüşmesi giderildi. 3 sn'lik ağ kesintisinden sonra görüntü 4–5 sn yerine kesinti biter bitmez döner; görüşme başında ve sonradan katılanda görüntünün ilk saniyelerdeki 3 sn'lik donması giderildi.
- **Web uygulaması sürümünü doğru söylüyor:** 4.2.x web derlemeleri kendini 4.1.0 diye tanıtıyordu (sürüm koda elle yazılmıştı); artık paketlemede veriliyor, bir test sürümleri eşit tutuyor.
- **Android'de mikrofonun güvenilirliği** ([docs/ANDROID-ARAMA.md](docs/ANDROID-ARAMA.md)): telefonun mikrofonu sistem çapında sessizde kalmışsa (başka bir arama uygulaması, telefon görüşmesi ya da önceki bir arama bırakmış) görüşmeye girerken açılır; eskiden paketler gidiyor ama içi sessizlik oluyordu. Görüşme bitince ses yönetimi gerçekten bırakılır (eş bağlantı artık `dispose` ediliyor): ilk aramadan sonra telefon "çağrı" ses kipinde kalmıyor, her arama ses yönetimini baştan başlatıyor. Mikrofonun göndericiye takılması bir an reddedilirse kendiliğinden yeniden denenir. Yeni: görüşme istatistiklerinden mikrofonun karşıya gidip gitmediği izlenir; gitmiyorsa önce kendiliğinden onarılır (iz yeniden takılır, mikrofon yeniden açılır), olmazsa görüşme ekranı "Mikrofonunuzun sesi karşıya gitmiyor" ya da "Mikrofonunuz yalnız sessizlik veriyor" der. Android'de mikrofon ayarları yalnız libwebrtc'nin okuduğu adlarla gönderilir.
- **Susmayan arama bildirimi**: uygulama arkadayken gelen arama, arayan açılmadan kapatınca artık hemen kalkar. Nedeni: "Hep bağlı kal" kapalıyken bağlantılar arka planda 45 s sonra uyutulurken çalan arama hesaba katılmıyordu; arama bu sürenin sonuna yakın geldiyse bağlantı çalarken kapanıyor, kapatma haberi gelemiyordu. Artık arama çalarken ya da sürerken bağlantılar uyutulmaz, çalan aramanın bağlantısı koparsa hemen yeniden bağlanılır, geç gelen bir çalma push'u bitmiş aramayı yeniden çaldırmaz.
- **Android'in arama sistemiyle tümleşme** (Telecom, self-managed; WhatsApp/Telegram gibi): Bluetooth kulaklıktan, araçtan ya da saatten Magnup aramasını yanıtlama, reddetme ve kapatma; Magnup görüşmesi sürerken gelen telefon görüşmesi yanıtlanınca Magnup görüşmesi beklemeye alınır ("Beklemede", sonra "Sürdürmek için dokunun"); telefon Magnup görüşmesinde olduğunu bilir; ses yolu (ahize, hoparlör, Bluetooth, kablolu kulaklık) sistemle paylaşılır, kulaklığın sessize alma düğmesi çalışır. Telecom'u desteklemeyen telefonlarda aramalar eskisi gibi çalışır.
- Android, telefon kilitliyken aramalar: "Hep bağlı kal" açıkken telefon uyurken bağlantılar yaklaşık 10 dakikada bir denetlenir ve ölü bağlantı hemen yeniden açılır; ağ değişince (Wi-Fi ↔ mobil) arka plandaki bütün bağlantılar da hemen denetlenir; gelen aramanın bildirimi gösterilirken telefon kısa süre uyanık tutulur. Ayarlar → Telefon: telefonun hiç bildirim servisi yoksa (Google servisleri ya da UnifiedPush uygulaması yok) artık "Aramalar bu telefonu uyandıramıyor" uyarısı çıkar (eskiden hiçbir uyarı çıkmıyordu); "Hep bağlı kal" açıkken pil iyileştirmesi açıksa ayrı uyarı.
- Bağımsız inceleme düzeltmeleri ([docs/TUR-25.md](docs/TUR-25.md)): çalarken bağlantısı kopan telefon, arama başka cihazda cevaplanınca da susar (push ile); web'de bir kişinin mikrofon ve ekran sesi birlikte gelince ses iki kez çalınmaz; uygulama öndeyken kulaklık/araç düğmesiyle cevaplama ve reddetme çalışır; Android'de aynı arama arama sistemine iki kez verilmez; "Hep bağlı kal" kapatılınca uyandırma alarmı Yakındakiler açıkken de durur; yedekli ses paketi tek datagramı aşmaz; `third_party/str0m` lisans tablosunda.

## 4.2.1 — 2026-12-24

- **Aramalar** ([docs/ARAMA-AKISI.md](docs/ARAMA-AKISI.md)): telefonda gelen arama artık tam ekran; Reddet, Yanıtla (görüntülü aramada Kamerasız / Görüntülü yanıtla) büyük ve adı yazılı düğmeler, her ekran boyutu ve yazı boyutunda ekranda. Yanıtla'ya basınca "Bağlanıyor…" görünür, ikinci basış bir şey yapmaz (4.2.0'da ikinci basış aramayı düşürüyordu). Masaüstünden aradığında telefonun (ya da tersi) karşı taraf açınca aramayı kendine çekmesi düzeltildi. Yanıt yoldayken Reddet'e basılırsa odaya katılınmaz. Bağlantı yokken Reddet ekranı hemen kapatır, ret bağlantı gelince gider. Bağlantı yanıtla birlikte koparsa yanıt yeniden gönderilir. İkiniz aynı anda birbirinizi ararsanız yanlış "başka görüşmede" hatası çıkmaz, gelen arama yanıtlanabilir. Kapatıp hemen yeniden aramak reddedilmez. Mikrofon yoksa ya da izni verilmediyse arama biter ve nedeni yazılır.
- Telefonda görüşme düğmeleri sığmadığında Kapat düğmesi kesilmez; sığmayanlar "Daha fazla" menüsüne gider.
- Sunucu: arama yalnızca arayanın aramayı başlattığı ve arananın cevapladığı cihazda sürer; arayanın öteki cihazları `answered_elsewhere` alır. Cevaplanıp 30 sn içinde iki tarafın da odaya gelmediği arama biter (önceden karşı taraf sonsuza dek bekliyordu). Cevaplandığında uzakta olan cihaza `ready` sonrası `call.state active` gider. Aynı cihazın ikinci `call.accept`'i aynı yanıtı alır. Protokol: PROTOCOL §10.5.
- **Android'de gelen arama her durumda yanıtlanır** ([docs/ANDROID-ARAMA.md](docs/ANDROID-ARAMA.md)): kilitli ya da ekranı kapalı telefonda arama artık uygulamayı değil, anında açılan yerel bir arama ekranını (arayan, büyük **Yanıtla** ve **Reddet**) gösterir; eskiden arama tam ekran açılınca zil susuyor ve uygulama başlarken ekranda yanıtlayacak bir şey kalmıyordu. Bildirime dokunmak onu artık kaldırmaz (uygulamanın çalma kartı gelene kadar çalar). Bildirimdeki **Reddet** kilidi açtırmaz ve uygulamayı açmaz. Arama ekranında ses tuşu zili susturur. Uygulamada çalma kartı açıkken güç tuşuna basılır ya da ana ekrana dönülürse arama bildirimle (kilitliyse tam ekran) çalmaya devam eder.
- Android, "Arka planda hep bağlı kal": telefon süreci öldürdüğünde (bazı üreticilerde son uygulamalardan kaydırınca), yeniden başlatınca ya da uygulama güncellenince bağlantı uygulama açılmadan geri gelir; eskiden bildirim "bağlı" görünüp hiçbir şey bağlı değildi ve aramalar çalmıyordu.
- **Arayüz denetimi** ([docs/ARAYUZ-DENETIMI.md](docs/ARAYUZ-DENETIMI.md)): bütün ekranlar ve pencereler küçük telefonlarda (320×568, 360×640), klavye açıkken, yan çevrilmiş telefonda, tablette ve masaüstünde, %100, %160 ve %200 yazı boyutunda, Türkçe, İngilizce ve sağdan sola uzun metinlerle denetlendi; bulunan taşmalar, ekran dışında kalan düğmeler ve küçük dokunma alanları düzeltildi. Öne çıkanlar: yan çevrilmiş telefonda ve klavye açıkken sohbet penceresi artık taşmaz (gerekirse kayar, mesajlar görünür kalır); bağlantı şeridindeki **Şimdi dene** telefonda her zaman görünür; telefonda gönder düğmesi 48 px ve ekran okuyucuda adıyla; küçük telefonda arama ve görüntülü arama ⋮ menüsünde, ad okunur kalır; tema düzenleyici, sunucu ayarları → Roller ve kaydedilenler telefonda tek sütun; içeriği uzun ~50 pencere büyük yazıda kayar; pencere kenar boşlukları küçük telefonda 16 px.
- Hatalar: toplu silme penceresi açılırken hata veriyordu; oyunlar sayfası yüklenirken çıkılınca hata veriyordu; 320 px telefonda sabit genişlikli bildirim çubukları hata veriyordu; toplu silmede "saat/mesaj" birimi İngilizcede de Türkçe yazıyordu; kanal satırı ekran okuyucuya adsız fazladan bir düğme olarak görünüyordu; iki adımlı doğrulamayı açma, radyo istasyonlarını ve hazır metinleri kaydetme düğmelerine iki kez basılınca istek iki kez gidiyordu.
- **Ekran taraması** (`app/test/ui_sweep_test.dart`, `ui_sweep_dialogs_test.dart`, `ui_a11y_test.dart`): ana ekranları ve 47 pencereyi bütün bu durumlarda kurup taşma, istisna, ekran dışı ya da örtülü ana düğme ve adsız dokunma hedefi arayan testler; CI'da her gönderimde çalışır.

## 4.2.0 — 2026-12-23

- **Windows uygulaması** ([docs/WINDOWS.md](docs/WINDOWS.md), karar 0058): Microsoft Store üzerinden (MSIX; Store imzalar ve günceller). Pencere kapatılınca bildirim alanında (tepside) çalışmaya devam eder; tepsi menüsü (Aç, Durum, Çıkış), okunmamış işareti tepside ve görev çubuğunda, "Windows açılınca başlat" (tepside başlar), tek örnek. Uygulama tamamen kapalıyken Windows bildirim servisiyle (WNS) içeriksiz "Yeni mesaj" ve Yanıtla/Reddet düğmeli gelen arama bildirimi gelir; düğmeler yalnız aramanın imzası (PROTOCOL §36) tutunca çalışır. Oyun sayfaları WebView2 ile uygulamanın içinde. Paket GitHub Actions'ta derlenir.
- **Windows'ta passkey** (Windows Hello, karar 0061 D.8): Windows uygulamasında passkey ile giriş (adlı ya da adsız) ve Hesabım → Passkey'ler'den passkey ekleme; Windows'un kendi WebAuthn arayüzü (`webauthn.dll`) kullanılır, güvenlik anahtarları (FIDO2) da çalışır. Android ve web'deki kural geçerli: uygulama yalnız bağlı olduğu sunucunun alan adı (ya da üst alan adı) için passkey ister. Windows 10 sürüm 1903 ve sonrası gerekir; daha eskide passkey düğmeleri görünmez. Sunucu değişmedi. Linux masaüstünde passkey yok (değişmedi).
- Güvenlik notları kapatıldı ([docs/TUR-24.md](docs/TUR-24.md)): Android'de kilitli telefonda arama tam ekran açıldıktan sonra bildirimdeki **Yanıtla** düğmesi artık çalışır (her düğmenin kendi anahtarı); gelen arama bildirimleri hesap ve arama numarasıyla ayrılır (iki sunucu aynı numarayı kullanabilir); aynı anda çok kez "şimdi yedekle" 10 yedek sınırını aşamaz; bir sunucuda aynı anda yeniden denenen kod e-postası görevlerine üst sınır (200; üstünde tek deneme).
- Bağımsız inceleme (4.2, [docs/TUR-24.md](docs/TUR-24.md)): şifreli bir kanalda şifreleme öncesinden kalan düz bir mesaj artık düz metinle düzenlenemez; şifreli kanal @everyone'a `VIEW` izni verilerek de herkese açılamaz; uygulama bir kanalın şifreli mesajını yalnız o kanalın penceresinde açar; kanaldan çıkarılan üye eski şifreli mesajını düzenleyemez.
- Şifreli kanalın hatırlanması (4.2, [docs/SIFRELEME.md](docs/SIFRELEME.md)): uygulama şifreli gördüğü kanalı bu cihazda kalıcı olarak hatırlar (kanalın sunucu kimliği ve şifreleme kimliğiyle; yeniden adlandırma kaydı taşır). Sunucu kanalı sonradan şifresiz, başka bir şifreleme kimliğiyle ya da daha düşük bir dönemle bildirirse kanal şifreli kalır, düz metin gönderilmez ve kanalda uyarı gösterilir. Şifreli kanalda şifreleme açıldıktan sonra şifresiz gelen mesajlar "⚠ Şifresiz:" işaretiyle gösterilir. Kanal nesnesinde değişmez `id` alanı (PROTOCOL §39.5).
- Protokol: `push.register` için `kind: "wns"` (Windows kanal adresi, yalnız `https://*.notify.windows.com`), PROTOCOL §37. Sunucu Windows kanallarına bekleme kuyruğu tutmaz; uyandırmaları hesabın diliyle ağ geçidine yollar.
- Bildirim ağ geçidi (`magnup-push`): Windows bildirim servisi (WNS) desteği; kimlik bilgileri `/etc/magnup-push/wns.json` (isteğe bağlı; yoksa WNS kapalı). Toast sözcükleri ağ geçidinin kendisinde, sunucudan gelmez; kanal adresi denetlenir, yönlendirme izlenmez. **Önce ağ geçidi, sonra sunucular güncellenir.**
- CI: Linux'ta her gönderimde testler (`.github/workflows/test.yml`), Windows Store paketi için `.github/workflows/windows.yml`.
- **Betikler İngilizce** (karar 0059): adlar, ekran mesajları ve yorumlar. `derle.sh` → `build.sh`, `derle-android.sh` → `build-android.sh`, `paketle-sunucu.sh` → `package-server.sh`, `paketle-site.sh` → `package-site.sh`, `paketle-android.sh` → `package-android.sh`, `android-imza.sh` → `android-sign.sh`, `magnup-guncelle.sh` → `magnup-update.sh`, `packaging/server/kur.sh` → `packaging/server/install.sh`, Android paketindeki `imzala.sh` → `sign.sh` (çıktı `signed/`, `BENI-OKU.txt` → `README.txt`), `site/kur-site.sh` → `site/install-site.sh`, `tools/imza-anahtari-olustur.sh` → `tools/create-signing-key.sh`, `tools/surum-imzala.sh` → `tools/sign-release.sh`. Kurulum komutu `curl -fsSL https://magnup.com/install | sh`; eski `/kur` adresi yok. `magnup-update.sh` seçenekleri İngilizce (`--server`, `--skip-deb`, `--skip-android`, `--skip-site`, `--keep`, `--yes`, `--dry-run`); eski Türkçe seçenekler bir sürüm daha uyarıyla çalışır. Eski dosya adları okunmaya devam eder: `~/.magnup/guncelle.conf`, `~/.magnup/imza.pub` (yenisi `release.pub`), `~/.magnup/magnup-yukleme.jks` (yenisi `magnup-upload.jks`), `packaging/surum-imza.pub` (yenisi `packaging/release.pub`). Kurulum betiği sonunda kurulum adresini yine doğru tanır (`/setup#…`).
- **magnup.com tamamlandı** (karar 0060): ayrı, JavaScript'siz **Gizlilik ve KVKK** sayfası (koddan yeniden doğrulandı: oturum IP'si, Windows bildirimleri, dizin ve katalog IP'leri, uygulamanın kendisinin aldığı bağlantı önizlemeleri, veri sorumlusu ve başvuru yolu, yurt dışına aktarım), **Kullanım koşulları**, **Künye ve iletişim**, **Yardım merkezi**, **Sunucu rehberi**, canlı **Durum** sayfası, **Basın ve marka** (logo dosyaları, renkler, hazır metinler, marka kuralları, zip), **Blog** ve RSS akışları; hepsi Türkçe ve İngilizce (`/en/…`), dil düğmesi sayfanın öbür diline gider. Ana sayfada GitHub bağlantıları, gerçek ekran görüntülerinden tanıtım videosu ve büyütülebilen galeri, Discord, Slack ve Matrix ile dürüst bir karşılaştırma, Windows (Microsoft Store) indirme kartı, güncel yol haritası, yeni sorular ve "Haberdar ol". Şirket bilgileri tek dosyada (`site/company.json`); boş alanlar "[doldurulacak]" görünür ve paketleme uyarır. `sitemap.xml` ve `robots.txt`.
- Bildirim ağ geçidi: `/health` adresi CORS başlığıyla (durum sayfası tarayıcıdan yoklar).
- **Bağlantı kaydı** ([docs/OZELLIKLER-4-2.md](docs/OZELLIKLER-4-2.md), karar 0061 §C): Magnup sunucusuna bağlanırken sunucu penceresine IRC istemcilerindeki gibi adım adım yazılır: bağlanılıyor, bağlandı (adres; TLS sürümü, anahtar değişimi ve şifre takımı; web'de tarayıcının söyleyebildiği kadarı), giriş yapılıyor/yapıldı, sunucunun adı, magnupd sürümü ve kuruluş tarihi, kullanıcı/çevrimiçi/kanal sayıları ve karşılama metni (MOTD). Hata olursa nedeni açıkça (adres bulunamadı, zaman aşımı, reddedildi, sertifika, TLS, Magnup sunucusu değil, protokol sürümü, giriş reddedildi, sunucu kapattı) ve kaçıncı denemede kaç saniye sonra yeniden deneneceği yazılır. Sunucu bağlı değilken her penceresinin üstünde geri sayımlı bir şerit ve **Şimdi dene** düğmesi.
- **Herkese açık kanalların hepsi kenar çubuğunda** (Discord gibi): herkese açık kanalı görebilen herkes kendiliğinden üyesidir, yeni açılan da hemen listeye düşer. Ayrılan ya da atılan kişi kendisi katılana kadar eklenmez. İstemediğin kanalı **gizle** (bütün cihazlarda; "Gizlenen kanallar" bölümünde durur) ya da **sessize al**. Kanal listesi kenar çubuğunda her zaman bir tık uzakta. Kapalı kanallar değişmedi.
- **Kaydedilenler bütün cihazlarda:** Magnup hesaplarının kaydettikleri sunucuda tutulur (mesajın kopyası değil, yalnız hangi mesaj olduğu); cihazdaki eski kayıtlar ilk bağlantıda taşınır. İstersen yalnız bu cihazda tutarsın. Şifreli özel mesajlar ve IRC mesajları her zaman yalnız cihazda kalır.
- **Medya ve dosyalar:** kanalın ve özel konuşmanın resimleri, videoları, dosyaları ve bağlantıları tek pencerede, sayfa sayfa. Şifreli konuşmalarda bu cihazda açılmış olanlar eklenir.
- **Takvime ekle:** etkinlik kartından `.ics` dosyası (masaüstü ve web); Android'de takvim uygulaması doldurulmuş olarak açılır.
- **Neler yeni** penceresi: güncellemeden sonraki ilk açılışta bir kez, blog yazısına bağlantıyla; Ayarlar → Hakkında'dan yeniden açılır.
- **Tema sistemi izler:** gece/gündüz ayarına göre seçtiğin açık ve koyu tema.
- **Yazı boyutu** %160'a kadar ve cihazın yazı boyutu ayarının üstüne eklenir; ekran okuyucu için etiketsiz simge düğmelerine etiket, kanal satırı tek seferde okunur.
- Protokol (PROTOCOL §38): `ServerInfo.created`, `ready.stats`, `ChannelState.hidden`, `channel.hide`, `saved.list/add/remove/clear`, `media.list`, olaylar `channel.hidden`, `saved.added/removed/cleared`; özellikler `public_channels`, `channel_hide`, `saved`, `media`, `stats`. Şema 35.
- **Görüşmeler** ([docs/GORUSMELER-4-2.md](docs/GORUSMELER-4-2.md), karar 0061 §A):
  - **Telefon kamerası artık yan görünmüyor:** telefonun gönderdiği yön bilgisi (RTP video-orientation) sunucuda iletilmiyordu; artık iletiliyor. Sunucu güncellenince eski uygulamalarda da düzelir.
  - **Ses kesilmesi ve robotik ses azaldı:** sunucu kaybolan bir ses paketinden sonra 60 ms bekleyip sesleri birden veriyordu; artık beklemiyor. %10 kayıpta dinleyicideki gecikme sıçraması 60 ms'den 3 ms'ye, 100 ms'yi aşan kesilmeler 7'den 0'a indi.
  - **Her katılımcının bağlantı kalitesi** (iyi / orta / zayıf) listede ve görüntü kutusunda görünür; sunucu gidiş-dönüş süresini ve paket kaybını ölçer (`voice.quality`, PROTOCOL §10.4).
  - **Kısıtlı ağlarda görüşme:** TURN artık TLS üzerinden de çalışır; `tls.mode = "auto"` sunucularda HTTPS portunda (443) kendiliğinden, ters vekil arkasında `voice.turn_tls_port` ile ([docs/SUNUCU-KURULUM.md](docs/SUNUCU-KURULUM.md)).
  - Android'de Ayarlar → Ses'teki yankı giderme, gürültü bastırma ve otomatik ses düzeyi artık gerçekten uygulanıyor (önceden telefonda yok sayılıyordu).
  - **Telefonda görüşme küçük pencerede** (resim içinde resim): görüntülü görüşmede uygulamadan çıkınca görüntü küçük pencerede sürer.
- **Android'de gelen arama düzeltildi:**
  - Uygulama son uygulamalardan kapatılınca "Arka planda hep bağlı kal" bağlantıyı açık tutuyor ama aramayı ve mesajları kimse okumuyordu (sunucu da telefon çevrimiçi diye bildirim göndermiyordu). Uygulamanın Flutter tarafı artık kapatılınca da çalışmaya devam eder; yeniden açılınca bağlantılar yeniden kurulur.
  - Bitişi kaçırılan bir arama (bağlantı o an kopuktu) uygulama kapatılıp açılana kadar sonraki bütün aramaları, uygulama açıkken bile, sessizce düşürüyordu. Artık sunucunun bildirdiği esas alınır, eski arama hattı kilitlemez.
  - Bildirim izni ya da "Gelen aramalar" türü kapalıysa uygulama kendi zilini çalar ve Ayarlar → Telefon'da uyarır.
  - Sunucu telefonu uyandıramıyorsa (bildirim ağ geçidinde Firebase anahtarı yok, ağ geçidi yok) uygulama bunu Ayarlar → Telefon'da söyler; arayan da "telefonu uyandırılamıyor" notu görür. Protokol: `push.register` cevabında `call_push`, yeni `push.status`, `call.start` cevabında `push` (PROTOCOL §13, §10.4).
- Bildirim ağ geçidi: `GET /v1/status` (`{fcm, wns, version}`); Firebase anahtarı yokken uyandırmaya `503`. **Önce ağ geçidi güncellenir.**
- **Kanallarda uçtan uca şifreleme** ([docs/SIFRELEME.md](docs/SIFRELEME.md) "Kanallarda uçtan uca şifreleme", karar 0061 §B): kapalı bir yazı kanalının yöneticisi kanal menüsünden açar (uyarılı onay; **kapatılamaz**). Mesajları, düzenlemeleri, dosyaları ve sesli mesajları yalnızca üyelerin cihazları okur. Her cihazın kanal için kendi gönderen anahtarı vardır ve mevcut şifreli özel oturumlarla (Double Ratchet) üyelerin cihazlarına dağıtılır; anahtar her mesajda ilerler, her mesaj imzalıdır. Yeni katılan yalnız katıldıktan sonrakileri okur (sunucu ondan önceki şifreli satırları geçmişte de göstermez); ayrılan, atılan ya da cihazı silinen sonraki mesajları okuyamaz (sunucunun "dönemi" artar, eski dönemle mesaj ve anahtar reddedilir, gönderenler yeni anahtar yapar). Anahtarlar haftada bir ya da 5000 mesajda bir de yenilenir. Başlıkta kilit ve ayrıntılar (okuyamayan üyeler, üyelerle güvenlik numarası); açılamayan satır "anahtar bekleniyor" ya da "siz katılmadan önce gönderilmiş" der. Şifreli geçmiş yedeği ve çoklu cihaz özel mesajlardaki gibi. Arama, sunucu bağlantı önizlemeleri, botlar ve bot komutları, web kancaları, zamanlanmış mesajlar, anket ve iletme şifreli kanalda çalışmaz; şikâyette çözülmüş metin yalnız şikâyet eden işaretlerse gider. 4.1 uygulamaları mesaj yerine "Bu kanal uçtan uca şifreli; güncelleyin" yazısı görür ve düz metin gönderemez.
- Protokol (PROTOCOL §39): `Channel.e2ee {id, epoch, since, by}`, `channel.e2ee.enable`, `e2ee.channel`, `e2ee.skey.send`, `e2ee.skeys`, `e2ee.skeys.ack`, olay `e2ee.skeys`; `msg.send`/`msg.edit` için `e2ee` `v: 3` (saklanan `extra.e2ee_ch`); `report.create` için `excerpt`; özellik `e2ee_channels`. Şema 37 (`channels.e2ee_*`, `e2ee_skeys`, dönem tetikleyicileri).

## 4.1.0 — 2026-12-23

- **İlk kayıtta doğrulama e-postası gelmemesi düzeltildi** ([docs/EPOSTA.md](docs/EPOSTA.md)): kod e-postası tek denemede gönderiliyor, alıcının posta sunucusu ilk postayı geçici olarak geri çevirince (greylisting) kayboluyordu; panelden sonradan gönderilen sıfırlama e-postası ikinci deneme olduğu için geliyordu. Kod e-postaları (kayıt, yeniden gönder, parola sıfırlama, panel) artık kendi görevinde gönderilir, geçici hatada 20 dakika boyunca yeniden denenir (kod değiştiyse ya da kullanıldıysa denenmez), yanıtı bekletmez ve bağlantı kapansa da gider. Doğrudan teslimde MX'in bütün adresleri (önce IPv4) denenir, sertifikası uymayan posta sunucusuna da şifreli gönderilir. Her başarısız deneme nedeniyle kayda yazılır; uygulama ve panel e-posta gecikince ya da gönderilemeyince bunu söyler.
- Kodunu girmeden e-posta adresiyle giriş yapmaya çalışan yeni üyeye doğrulama kodu gitmiyordu ("yeniden gönder" ve doğrulama yalnız kullanıcı adını tanıyordu); artık e-posta adresi de olur.
- **Uçtan uca şifreleme sertleştirildi** ([docs/SIFRELEME.md](docs/SIFRELEME.md) "İlk aşama anahtarının imzası"): ilk aşama anahtarı artık hesap imza anahtarıyla imzalanır (`ksig`, PROTOCOL §35), böylece güvenlik numarası onu da kapsar; uygulama her kişinin anahtarını sabitler ve imzasız bir değişikliği kullanmaz. İleri gizlilikli bir konuşma ilk aşamaya sessizce düşmez; bilinen bir anahtar kaybolunca şifresiz gönderilmez. Açılan mesajların deposu ve oturum onarımı gönderene ve konuşmaya bağlı. Yakındakiler özel mesajları aynı denetimden geçer. Önceki sürümlerle kurulmuş hesaplar imzayı kendiliğinden ekler; 4.0 sunucu ve uygulamalarıyla çalışmaya devam eder.
- Şifreli ekler: çözülen dosyaların önbelleği dosya anahtarına bağlı; diske açılan dosyalar yalnızca kullanıcının açabildiği bir klasörde; indirme boyut ve süreyle sınırlı.
- Yakındakiler (aynı ağ): el sıkışmayı bitirmemiş bağlantılara ve işaretlerin başlattığı aramalara sınır.
- Güvenlik (giriş ve oturumlar): e-postayla gelen kodlara hesap başına birikimli sınır (15 dakikada 10, günde 30 yanlış); parola denemesi denetlenmeden önce sayılır; IPv6 adresleri /64 ağına göre sayılır; bot ve web kancası hesapları parola sıfırlayamaz.
- Yarım kalmış kayıt yeniden başlatılınca ilk parola kalır; kayıt kapatılınca bekleyen kayıtlar silinir; yetkisi kalmayan kişinin davetleri geçmez; `silinmis-` adları alınamaz.
- Çıkış aynı oturumun bütün bağlantılarını kapatır; oturum kapatma, parola sıfırlama, askıya alma ve silme görüşmeleri, oyun sayfalarını ve Yakındakiler sertifikalarını da hemen bitirir.
- İki adımlı giriş: kod bir kez kullanılır; açıkken passkey eklemek kodu da ister (uygulama ve panel). Yöneticiler için iki adımlı giriş kuralı panelin her isteğinde ve `/announce`'ta geçerli; bu kuralı ve denetim kaydı süresini (en az 7 gün) yalnızca sahip değiştirir.
- Zamanlanmış mesajlar askıdaki/silinmiş hesaplardan ve kapsamı kalmayan botlardan gitmez; hesap silme passkey'leri ve cihazları da siler; panel değişiklikleri denetim kaydına yazılır; susturulmuş web kancası yazamaz; doğrudan e-posta yalnızca genel adreslere gider.
- Sunucu: botların anahtarını yenileme, yetkilerini değiştirme ve silme, askıyı kaldırma ve kanal yasağını kaldırma artık rütbe kuralına uyar (yalnızca kendinden aşağıdakiler için; sahip hepsi için).
- Sunucu: yedek ayarları yalnızca sahibin; "şimdi yedekle" ile alınan yedekler döndürülmez (yöneticiler en çok 10 tane alabilir). Bildirim geçidi ve denetim kaydının saklama süresi de yalnızca sahibin.
- Sunucu: paneldeki dosya listesi yöneticilere özel mesaj dosyalarının ve henüz gönderilmemiş dosyaların bağlantısını vermez.
- Sunucu: rol vermek, turnuva ödülü ve kanal izinleri kişinin kendi izin ve rütbesiyle sınırlı; ödül rolü verilirken yeniden denetlenir. Turnuva duyurusu yalnızca kurucunun yazabildiği kanala gider.
- Sunucu: kanal susturması kanaldan çıkıp girince kalkmaz; kanal başka kategoriye taşınınca göremeyenler çıkar; bağlantı ya da konuşma izni alınınca sesli odadaki kişi çıkarılır ya da susturulur.
- Sunucu: yetkileri sınırlı bot anahtarları adı geçmeyen yöntemleri kullanamaz (bütün yetkiler verilmediyse); bot anahtarı panele girmez.
- Sunucu: daha küçük düzeltmeler (silinen ilgi rolleri, "herkesi ekle", susturulmuş üyenin bot komutu, otomatik moderasyon uyarıları, telsizde sıra, hesap silmede şifreleme anahtarları, katalog botunun webhook'u, adres sınırları, dışa aktarma sınırı).
- Güncelleme betiği paketlerin sürümünü tam olarak karşılaştırır ve yanlarında `.sha256` varsa denetler; paketleme betikleri `.sha256` yazar.
- Uygulama: gelen arama bildiriminin düğmeleri yalnız uygulamanın kendi bildiriminden gelince çalışır; eşleşmeyen bir arama bildirimi uygulamayı kilit ekranının üstünde bırakmaz. Arama bildirimleri ve arama durumu yalnız ait oldukları hesaba uygulanır; sunucunun kendine verdiği ad başka bir sunucunun adresi yerine geçmez. UnifiedPush'ta yalnız şifreli arama bildirimleri çalar.
- Uygulama: passkey ile giriş ve passkey ekleme yalnız bağlı olunan sunucunun alan adı (ya da üst alan adı) için yapılır (Android ve web).
- Uygulama: sunucudan gelen bağlantılar (resim, dosya, bot kartları ve düğmeleri, kaynak kodu bağlantısı, veri dışa aktarma) ve oynatılan adresler (radyo, sesli mesaj, telsiz) yalnız http(s) ise açılır.
- Uygulama (Android): bekleyen mesajlar her sunucudan ayrı ayrı, süre ve boyut sınırıyla alınır; yavaş bir sunucu diğerlerinin bildirimlerini bekletmez. Bildirimler hesap başına ayrılır, farklı sunucuların bildirimleri birbirinin yerine geçmez.
- Uygulama: "Her şeyi sil" profil, sunucu ve kişi bilgilerini ayar dosyasından da siler, telefonun bildirim kaydını sunuculardan kaldırır ve bildirim adresini yeniler. Bir sunucu kaldırılınca onun bildirim kaydı da silinir.
- Uygulama: bot etkileşimleri ve kişi resimleri ait oldukları sunucuya göre tutulur; oyun masasında engellenen kişinin tepkileri görünmez; masadan çıkınca masanın ses odasından da çıkılır.
- Uygulama: oyunlarda (bilgi yarışması, kâğıt masası, tavla, turnuva) sunucudan gelen sayılar sınırlandı; ek indirme, yükleme yanıtı ve IRC satırı boyutları sınırlı; IRC'de otomatik CTCP yanıtları yalnız kişiye ve az sayıda gönderilir; yerel geçmiş uygulama açıkken de budanır.
- Uygulama: yerel ağ adreslerinin (192.168.x.x, .local…) bağlantı önizlemesi kendiliğinden yüklenmez, tıklayınca yüklenir. Linux'ta bildirim metni düz yazı olarak gösterilir; ses kayıtları yalnız kullanıcının açabildiği geçici klasöre yazılır ve gönderilince silinir.
- Uygulama (Android): Yakındakiler'de aynı anda açık Bluetooth bağlantısı sayısı sınırlı.
- Sunucu: profil resmi işleme (üye resimleri ve IRC resimleri) ortak bir bellek bütçesiyle sınırlı; resim tam boy kopyalanmadan kırpılır ve küçültülür. Üye başına saatte 20 profil resmi.
- Sunucu: UnifiedPush adresleri, dizin eşitlemesi, bot kataloğu ve radyo "şimdi çalıyor" isteği iç ağ adreslerine gitmez (alan adı olmayan sunucularda da); geliştirme için `[bots] allow_private_hosts`. Özel adres listesine yerel NAT64, 6to4, site-local ve ayrılmış aralıklar eklendi.
- Sunucu: TURN'de kullanıcı başına (8) ve adres başına (64) tahsis sınırı, adres başına 16 TCP bağlantısı, kimliksiz UDP isteklerine saniyede sınırlı yanıt. Medya portunda adres başına 8 ICE-TCP bağlantısı; ilk paket ICE denetimi olmalı.
- Sunucu: medya iş parçacığının paket kuyruğu sınırlı; yeni adresten gelen paket yalnız adını verdiği bağlantıya sorulur.
- Sunucu: konuşma, kamera ve ekran izinleri ile sunucu susturması, açılan medya hatlarının kendisine uygulanır; katılımcı başına en çok dört hat iletilir.
- Sunucu: arama bitince arananın başka sesli odadan çıkarılması düzeldi; oyun masası sesli odası kanal erişimini izler; sahnede dinleyiciye alma ve susturmayı kaldırma rütbe ister; sonlanan oturumun sesli katılımı hemen biter.
- Sunucu: dizinde aynı sunucu için birden çok kayıt anahtarı geçerli, her anahtar tek deneme; `:443` adın parçası sayılmaz; şikâyetlere toplam sınır. Katalogda bekleyen kayıt sınırı, IPv6 /64 başına sınır ve onayın incelenen sürüme bağlanması.
- Sunucu: `game.ticket` kişi başına sınırlı; satrançta beraberlik teklifi sırasında yalnız sırası gelen oynar; `/unwarn` `/warn` ile aynı kurallara uyar; `/member` ve `/stats` yalnız herkese açık kanalları sayar; yükleme kotası paralel yüklemede de korunur.
- Sunucu: giriş yapmamış WebSocket bağlantıları adres başına 32 ile sınırlı ve 30 saniyede `hello` göndermeli. Lua kalıp maliyeti başlangıç konumlarını da sayar.
- Bildirim ağ geçidi (`magnup-push`): adres sınırı önce uygulanır, tablolar sınırlı, vekil adresi sağdan okunur.
- **Linux güncellemeleri imzalı** ([docs/SURUM-IMZA.md](docs/SURUM-IMZA.md)): masaüstü uygulaması yeni sürümü yalnızca uygulamaya gömülü Ed25519 anahtarıyla imzalıysa (`.deb.sig`) kendisi kurar; imzasız ya da imzası tutmayan paketi kurmaz. Anahtarsız derlenmiş uygulama indirme sayfasını açar. Paketleme betikleri ve `magnup-guncelle.sh` imzayı atar ve denetler.
- Sunucu kurulumu: Postfix'i kuran root yardımcısı, magnupd'nin klasöründeki bağlantıları (symlink) izlemez.
- magnup.com: Caddy yönetim arayüzü yerel bir porttan değil, yalnız Caddy'nin açabildiği bir soketten çalışır; site kurulumunun doğrulama kaydı paylaşılan /tmp'de sabit bir dosyaya yazılmaz.
- Dama: çok sayıda daması olan konumlarda taş alma araması sınırlı süre ve bellekte biter (en çok alan diziler aynen bulunur; seçenek listesi en çok 256 hamle).
- İki adımlı girişi açmak ve şifreleme anahtarını değiştirmek hesap parolasını da ister (PROTOCOL `password_required`). 4.0 ve önceki uygulamalarda bu iki işlem 4.1'e güncelleyene kadar çalışmaz; uygulama güncelleme gerektiğini söyler. İki adımlı giriş açıkken passkey eklemek de kodu istediği için 4.0 uygulamalarında bu da güncellemeye kadar çalışmaz ("iki adımlı giriş kodu gerekiyor" der).
- Gelen arama bildirimleri doğrulanır (PROTOCOL §36): uygulama her sunucuya kendi arama anahtarını verir, sunucu bildirimi bu anahtarla imzalar ve telefon yalnız doğrulanan bildirimle çalar. 4.1 öncesi sunucuların aramaları push'la çalmaz; uygulama açıksa bağlantı üzerinden gelir. Bildirim ağ geçidi (`magnup-push`) yeni alanı geçirir; sunuculardan önce güncellenmeli.
- Sunucu: TURN kimlik bilgileri oturuma bağlı; oturum kapatılınca, hesap askıya alınınca ya da silinince kısa sürede geçersiz olur. ICE-TCP ve TURN-TCP bağlantıları iş parçacığı yerine görev olarak çalışır.
- Sunucu: değiştirilen ya da kaldırılan profil resminin dosyası, başka hesap kullanmıyorsa silinir; kimsenin kullanmadığı eski dosyalar saatlik temizlikte silinir. IRC profil resimleri son yüklemeden 90 gün sonra silinir (panelde ayarlanabilir).

## 4.0.1 — 2026-12-23

- **Bildirimler telefonda** (karar 0054): zil artık her pencerenin başlığında; basınca bildirimler alttan açılan bir sayfada görünür (önceden liste ekranın dışına düşüyordu). Geniş ekranda liste pencerenin içinde kalır, yer yoksa zilin üstünde açılır. Zil bütün sunucuların bildirimlerini sayar; yalnız başka bir sunucuda bahsedilme ya da özel mesaj varsa nokta gösterir. Listenin üstünde "Diğer sunucularda yeni" satırı: dokununca o sunucunun ilgili penceresi açılır. Sunucu çubuğundaki rozetler Magnup gelen kutusunu da sayar. Kanalda mesajıma verilen yanıt da bahsedilme gibi bildirilir. Bildirim kartları dar ekrana sığar.
- **Sunucu menüsü yalnız o sunucunun** (karar 0054): sunucu adına basınca açılan menüde artık bütün sunucuların listesi yok (sunucu değiştirmek soldaki çubuktan). Magnup sunucusunda Kanal listesi, Sunucu ayarları (yetki varsa), Kurallar (kural varsa), Yakındakiler, Güvendeyim, Hesabım; IRC sunucusunda Kanal listesi, Oper girişi ya da IRC operatör paneli, Yoksayılanlar. İkisinde de Bağlan/Bağlantıyı kes, Sunucuyu düzenle, Sunucuyu kaldır.
- **Android simgesi beyaz zeminli** (karar 0054): uyarlanabilir simgenin ve eski Android sürümlerindeki simgenin arka planı beyaz; maskot aynı. Açılış ekranı ve pencere zemini koyu kalır.
- **Cevaplanınca kapanan aramalar düzeldi** (karar 0054): 4.0.0 sunucusunda medya iş parçacığı, bağlantısı henüz kurulmamış birine iletilecek ses ya da görüntü olduğunda bir zamanlayıcıda sonsuza dek dönüyordu: aranan cevaplayınca bağlantısı kurulamıyor, uygulamalar 10 saniye sonra odadan çıkıyor ve bu aramayı bitiriyordu. Takılan iş parçacığı sunucu yeniden başlatılana kadar bütün aramaları ve sesli odaları durduruyordu. Sunucu düzeltmesi tek başına yeterli: 4.0.0 uygulamaları güncellemeden çalışır. Ayrıntı: [docs/GORUSMELER-4-0.md](docs/GORUSMELER-4-0.md#401-düzeltmesi).
- Sunucu, bağlantısı kurulmamış katılımcıya medya iletmez; bağlanınca görüntü yeni bir anahtar kareyle başlar. Günlükte arama sonu (`arama N bitti: …`) ve medya iş parçacığının cevap vermemesi yazılır.
- Uygulama: arayanın çalarken kurduğu bağlantı başarısız olursa aramayı artık kapatmaz (`voice.leave` göndermez); arama cevaplanınca yeniden katılır.

## 4.0.0 — 2026-12-22

**Öne çıkanlar:** **komutlar İngilizce** ve **çok dil** (uygulama, sunucu ve panel Türkçe ve İngilizce); **görüşmeler** daha hızlı açılıyor, ağ değişince kopmuyor, kötü ağda ses öncelikli; uygulama kapalıyken **gelen arama bildirimi** (kilit ekranında tam ekran).

- **Komutlar İngilizce ve her dilde aynı** (karar 0053): `/dice`, `/coinflip`, `/poll`, `/game`, `/radio`, `/events`, `/remind`, `/status`, `/rules`, `/snippet`, `/help`; yönetim `/kick`, `/ban`, `/mute`, `/slowmode`, `/clear`, `/topic`, `/announce`. Seçenek adları da İngilizce (`/ban user duration reason`). Türkçe adlar kaldırıldı. Süreler `10m 2h 1d 1w` (eski `10dk 2sa 1g 1hf` de geçer). Menüde açıklamalar kişinin dilinde; `/help zar` gibi açıklamadaki bir kelimeyle de komut bulunur. Paneldeki komut ayarları yeni adlara taşınır.
- **Sunucunun bütün metinleri kişinin dilinde:** hatalar, kanal sistem satırları (aynı kanalda herkes kendi dilini görür, geçmişte de), komut cevapları, oyun ve turnuva metinleri, e-postalar ve bildirimler. Dil, uygulamanın bildirdiği dil ya da hesabın dili; `account.update {locale}` ile değişir (PROTOCOL §34).
- **Yönetim paneli İngilizce ve Türkçe:** tarayıcının diliyle açılır, kenar çubuğunda dil seçimi; seçim hatırlanır. Sağdan sola diller için hazır.
- **Bot API:** komutlar ve seçenekler için isteğe bağlı `description_i18n`; botlar artık yerleşik bir komutun adını da kaydedebilir (listede `ad (Bot)`).
- **Hatalar:** `{code, msg, key, args}` — `msg` bağlantının dilinde.
- **Hazır botların komutları da İngilizce** (karar 0053 Ek 2): `/level`, `/leaderboard`, `/feeds`, `/scheduled`, `/giveaway`, `/pick`, `/teams`, `/warn`, `/warnings`, `/unwarn`, `/stats`, `/member`; seçenekler `user`, `prize`, `duration`, `winners`, `options`, `count`, `people`, `reason`, `all`. Türkçe adlar kaldırıldı; kurulu botlar yükseltmede yeni adlara geçer, paneldeki komut ayarları taşınır. Botların cevapları, kartları ve panel formları okuyanın dilinde; kutlama, sayaç ve duyuru metinlerinde İngilizce yer tutucular (`{user}`, `{level}`, `{members}`, `{server}`, `{date}`…) ve eskileri birlikte çalışır ([docs/BOT-MAGAZASI.md](docs/BOT-MAGAZASI.md) §1.0).
- **Kalan sunucu metinleri de çevrildi:** görüşme ve arama hataları, arama kayıtları ("📞 Cevapsız sesli arama" okuyanın dilinde), sunucu dizini ve topluluk kataloğu, Lua betik hataları, AzuraCast kancası, DNS yardımı, turnuva gerekçeleri, veri dışa aktarmadaki BENİ-OKU (hesabın dilinde). Komut satırı (`magnupd` CLI) ve sunucu günlüğü Türkçe kalır.
- Veritabanı şeması 33 (`users.locale`, `bot_commands.description_i18n`) ve 34 (hazır bot komutlarının yeni adları).
- **Daha küçük sunucu programı:** fat LTO ve tek codegen birimiyle `magnupd` 36,9 MB'tan 31,1 MB'a indi (sıkıştırılmış 14,8 → 13,3 MB) ([docs/PERFORMANS.md](docs/PERFORMANS.md) §8).
- **Görüşmeler, sunucu** ([docs/GORUSMELER-4-0.md](docs/GORUSMELER-4-0.md), PROTOCOL §10.3):
  - Yavaş bağlantılı tek bir kişi (TCP üzerinden) artık bütün odaların sesini takılatmıyor (ölçümde en uzun boşluk 429 → 31 ms).
  - Kaybolan tek bir ses paketi o kişinin sesini ~300 ms durdurmuyor (%3 kayıpta en uzun boşluk 350 → 100 ms).
  - "Konuşuyor" bilgisi yalnızca odadakilere, yeni `voice.speaking` olayıyla gider; kanalın bütün üyelerine tam katılımcı listesi gönderilmez.
  - Susunca daha az veri: sunucu Opus DTX ister.
  - Kötü ağda ses öncelikli: bağlantı yetmezse görüntü durur, ses kalır; görünmeyen görüntüler alınmaz (`voice.layers` "off"); katman seçimi ölçülen bit hızıyla.
  - Bağlantı kopunca görüşme 30 s sürer; uygulama `voice.resume` ve ICE yeniden kurmayla kaldığı yerden devam eder.
  - Arayan çalarken bağlantısını hazırlar; sunucu teklifi bağlantı kurulmadan gönderebilir.
  - Uygulama kapalıyken de arama ulaşır: telefona yüksek öncelikli arama bildirimi (FCM, UnifiedPush) ve çalma bitince `call_end`; çalma 45 s; kişi başına dakikada 5 arama.
  - TURN: tahsis başına iş parçacığı yok, TCP için sınırlı kuyruk, 2000 tahsis.
  - Ölçüm aracı: `examples/voice_bench.rs`.
- **Görüşmeler, uygulama** ([docs/GORUSMELER-UYGULAMA-4-0.md](docs/GORUSMELER-UYGULAMA-4-0.md), karar 0053 §B):
  - **Hızlı açılış:** odaya katılma, mikrofonun açılması ve bağlantının kurulması aynı anda; görüntülü aramada kamera da birlikte açılır (100 ms'lik bekleme döngüsü kalktı). Arayan, telefon çalarken bağlanır; karşı taraf açınca ses hemen akar. "Yanıtla"ya basınca mikrofon, sunucu yanıtı duyarken açılır. Sinyal mesajları sırayla işlenir: sunucunun teklifi bizimki yanıtlanmadan gelse de kaybolmaz.
  - **Sessizdeyken hiçbir şey gönderilmez** (önceden saniyede 50 boş paket gidiyordu); konuşulmayan anlarda Opus DTX ile neredeyse hiç veri gitmez.
  - **Bağlantı değişince görüşme sürer:** Wi-Fi ↔ mobil geçişte, ağ kopup gelince ya da sunucu bağlantısı yeniden kurulunca görüşme kendiliğinden toparlanır; bu sırada "Yeniden bağlanıyor…" görünür.
  - **Görünmeyen görüntü alınmaz:** ekranda olmayan kutuların, başka pencereye geçilince ya da uygulama arkadayken görüntüleri gelmez; dönünce kaldığı yerden.
  - **Telefonda:** sesli bire bir arama telefon kulaklığından, görüntülü arama ve odalar hoparlörden başlar; arama ekranında kulaklık / hoparlör / Bluetooth / kablolu kulaklık seçimi; Bluetooth kulaklık bağlanınca ses ona geçer, ayrılınca geri döner; kulaklıktan konuşurken yakınlık sensörü ekranı karartır. Telefondan gelen görüntü artık birkaç kalitede (simulcast) gider. Uygulama arka plana geçince kamera kapanır, diğerleri görür; dönünce yeniden açılır.
  - **Gelen arama bildirimi (Android):** uygulama kapalıyken ya da arkadayken gelen arama, kilit ekranında da tam ekran çalar (Android 12+ arama biçiminde), telefonun zil sesi ve titreşimle; **Yanıtla** / **Reddet** uygulamayı açıp bağlanır. Arama iptal edilince, başka cihazda yanıtlanınca ya da 45 saniyede kaybolur. Android 14'te tam ekran için izin Ayarlar → Bildirimler → Telefon'dan verilir. Google servisi olmayan telefonlarda UnifiedPush ile aynı şekilde çalışır.
- **Uygulama İngilizce ve Türkçe:** bütün arayüz metinleri çeviri dosyalarında (`app/lib/l10n/app_en.arb` kaynak, `app_tr.arb`); ilk açılışta cihazın dili, desteklenmiyorsa İngilizce. **Ayarlar → Dil**'den yeniden başlatmadan değişir; dil Magnup sunucularına bildirilir (`hello`/`auth` ve `account.update` içinde `locale`), sunucunun iletileri o dilde gelir. Göreli zamanlar, gün başlıkları, çoğullar dile göre; Türkçe ekler (#genel'de) yalnız Türkçede ([docs/COK-DIL.md](docs/COK-DIL.md)).
- **Uygulama komutları İngilizce:** `/join`, `/leave`, `/msg`, `/away`, `/back`, `/list`, `/whois`, `/theme`, `/np`; Türkçe adlar (`/katıl`, `/ayrıl`, `/tema`…) kaldırıldı. `/leave` IRC'de PART olarak gider, `/part` çalışmaya devam eder. Komut menüsü açıklamada da arar ("zar" yazınca `/dice` bulunur).
- **Sağdan sola hazırlığı:** düzenler yöne bağlı (başlangıç/bitiş); Arapça ve Farsça eklenince ekran aynalanır. Uzun dillerde taşan birkaç düzen düzeltildi (tema başlığı, karşılama ekranı, 101 masası, oyun ses çubuğu).
- **Görüşme ekranları ve bildirimler de iki dilli:** ses çubuğu, bağlantı ayrıntıları, ekran paylaşımı, ses yolu seçimi, gelen/giden arama kartı, hata ve bildirim metinleri. Android'in kendi gösterdiği metinler (gelen arama bildirimi, **Yanıtla** / **Reddet**, bildirim kanalları, arka plan bildirimi) ve uygulama kapalıyken gelen mesaj bildirimleri de Ayarlar'da seçilen dilde. Bildirim gizliliği notu: mesaj bildirimleri içerik taşımaz, gelen arama bildirimi telefon çalabilsin diye arayanın adını taşır.
- **Masaüstü ve Android'de dil ilk anda sunucuda:** Rust çekirdeği `hello` ve `auth.resume` içinde uygulamanın dilini gönderir; IRC'nin yerel uyarıları ("Kullanım: …", "Bağlanılamadı: …") anahtarla gelir ve uygulamanın dilinde gösterilir.
- **Telsiz:** kanal ayarlarındaki "Seslerin saklanma süresi" sunucunun izin verdiği sürelerle; yalnızca kanalı yönetenler değiştirir, değişiklik telsiz ekranında hemen görünür.
- **Çeviri denetimi:** `tools/i18n-check.py` tek betikte sunucu, panel ve uygulama dosyalarını denetler: eksik/fazla anahtar, tutmayan yer tutucu, ICU hatası, kullanılmayan anahtar ve kodda kalan Türkçe metin; testlerde çalışır.
- **Bağımsız inceleme düzeltmeleri:** adında ya da başlığında özel bir Unicode karakteri (U+FDD0–FDD2) olan bir dosya, besleme başlığı, radyo şarkısı veya dizin kaydı artık kanal geçmişini ve canlı mesajları bozmuyor (önceden çerçeve yarıda kesiliyor, uygulama geçmişi yükleyemiyordu); sunucu adı çok uzun (ör. emojili) olunca da telefon çalıyor (arama bildirimi ağ geçidinin sınırına sığdırılır); aynı aramayı iki cihazdan aynı anda yanıtlayınca yalnızca biri alır. Panelde İngilizcede hata bildirimleri yeşil "başarılı" görünüyordu, artık kırmızı; İngilizce panelde kalan Türkçe sözcükler (davetle, reddedildi, iptal, kopyala, yinelenen etkinlik aralığı "her 3 haftada") çevrildi; Türkçe panelde ve belgelerde kalan `/kalıp` adı `/snippet` oldu; sitedeki komut listesi yeni adlarla.

## 3.2.0 — 2026-12-22

**Öne çıkanlar:** yeniden tasarlanan **mesaj kutusu** (Mesajlar ve Etkinlik sekmeleri, tek tek okundu, kaydırma, sessize alma, arama); kapsamlı **güvenlik denetimi**; kod temizliği ve belirgin **hız** artışı (geçmiş 3 kat, büyük kanala girme 2,5 kat hızlı).

- **Bağlantı kurulurken olay kaybı yok:** oturum açılınca ilk gelen olay artık her zaman `ready`; o hazırlanırken olanlar (yeni mesajlar, çevrimiçi durumu, kanala eklenme) hemen arkasından sırayla gelir. Önceden bunlar `ready`'den önce gelip anlık görüntüyle eziliyordu (ör. bağlanırken eklendiğin kanal "ayrıldın" görünüyordu); okunmamış sayısı da iki kez sayılmaz (PROTOCOL §3.3).
- **"Masan bekliyor" hapı** telefonda pencerelerin, alt sayfaların, menülerin ve açılan sayfaların üstünde kalmıyor; ana sayfaya dönünce yeniden görünür.
- **101 yatay telefonda:** deste, gösterge, atılan taşlar ve el bilgisi masanın iki yanında birer sütunda; açılan perler masanın bütün yüksekliğini kullanır. Çentikli ve küçük telefonlarda da ıstaka tek sıra (önceden üç sıraya düşüp masaya yer kalmıyordu). Dikey ekranda el bilgisi dar masada taşmıyor.
- **Oyun masası yatay telefonda:** alt çubuğun düğmeleri (tepki, söz, ses, sohbet) üst çubuğa taşındı; tahta bir satır daha yüksek.
- **Güvenlik denetimi** ([docs/GUVENLIK.md](docs/GUVENLIK.md) → "3.2 denetimi"):
  - Yöneticiler artık sahibin ya da kendi rütbesindeki birinin hesabına parola sıfırlama kodu gönderemez, oturumlarını kapatamaz; e-posta ayarlarını yalnızca sahip değiştirir; panelin kayıtlar sayfasında kodlar yöneticilere gizli görünür.
  - Giriş sınırları: bir adresten 15 dakikada 20 yanlış parola (uygulama ve panel birlikte), bir hesaba 15 dakikada 10 yanlış iki adımlı kod; uygulama içinde yeniden sorulan parola da hesap başına sınırlı. Aynı anda çalışan parola özeti sayısı sınırlı.
  - UnifiedPush adresi iç ağa çözülürse bildirim gönderilmez; olayları okumayan bağlantı 10 000 bekleyen çerçevede kapanır; bir adrese dakikada en çok bir doğrulama kodu.
  - Panel ve web uygulaması başka sitelerin çerçevesinde açılmaz (`X-Frame-Options`, `frame-ancestors`), her cevapta `nosniff`; IRC profil resmi sınırı sahte `X-Forwarded-For` ile aşılamaz; kurulum anahtarı sabit zamanlı karşılaştırılır; `quick-xml` 0.41; systemd biriminde `UMask=0027`.
  - Bağımsız inceleme: nginx gibi adresi sona ekleyen bir vekilin arkasında giriş sınırı sahte `X-Forwarded-For` ile aşılamaz (adres sağdan okunur); bot anahtarlarının kapsamları mesaj kutusunu da kapsar (`messages.read`).
- **Mesaj kutusu yeniden tasarlandı:** iki sekme. **Mesajlar**: her özel konuşma tek satır (avatar, ad, son mesajın ilk satırı, saat, okunmamış sayısı). **Etkinlik**: anmalar, yanıtlar ve dizi yanıtları kanal ve mesaj başına gruplanır ("Ece ve 3 kişi seni #genel'de andı", "Kerem mesajına yanıt verdi"), gün başlıklarıyla (Bugün, Dün, Bu hafta, Daha eski). Kutuyu açmak artık her şeyi okundu yapmaz: öğe dokununca okunur, bir de **Tümünü okundu yap** düğmesi var; okundu durumu sunucuda tutulur, bütün cihazlarda aynıdır. Telefonda sağa kaydır: okundu, sola kaydır: gizle; bilgisayarda fareyle üzerine gelince düğmeler. Kutuda kişi adına ya da metne göre arama ([docs/GELEN-KUTUSU.md](docs/GELEN-KUTUSU.md)).
- **Sessize alma:** bir kanal ya da özel konuşma sessize alınınca mesaj kutusuna, okunmamış sayısına ve telefon bildirimlerine düşmez; bütün cihazlarda geçerli. Öğenin menüsünden ya da sohbetin üst menüsündeki **Bildirimler → Sessiz** seçeneğinden açılıp kapanır.
- **Protokol:** §17 genişledi: `inbox.activity`, `inbox.chats`, `inbox.unread`, `inbox.hide`, `inbox.mute`, `inbox.search`; `inbox.read` gruplar, konuşmalar ve sekmeler için; olaylar `inbox.changed`, `inbox.muted`, genişleyen `inbox.unread` ve `inbox.new`; `ready` içinde `inbox_muted`. 3.0/3.1 uygulamalarının `inbox.list` ve `inbox.read` istekleri çalışmaya devam eder. Veritabanı şeması 32 (`inbox_items`, `inbox_groups`, `inbox_prefs`).
- **Eski sunucularda mesaj kutusu:** 3.2 uygulaması 3.0/3.1 sunucusunda da mesaj kutusunu açar (anmalar ve özel mesajlar eskisi gibi tek tek); gizleme, sessize alma ve arama sunucunun 3.2 olmasını ister.
- **Mesaj kutusu hızı:** liste artık her açılışta mesajları baştan taramaz; öğeler mesaj gönderilirken yazılır, liste ve sayılar dizinden sayfa sayfa okunur (3.0 incelemesinden kalan iş).
- **Kod temizliği ve hız** ([docs/TEMIZLIK-3-2.md](docs/TEMIZLIK-3-2.md)): kullanılmayan kod, panel stilleri ve bağımlılıklar silindi (özellik kaldırılmadı). Sunucu sorguları hazır deyim önbelleğinden: 2 000 kişilik ölçümde mesaj geçmişi ~3 ms → ~1 ms, büyük kanala katılma ~19 → ~7,5 ms, eski `inbox.list` ~5,3 → ~1,7 ms. Olaylar bütün bağlantılara tek kopyayla gider; ankette oy ve oyun daveti büyük kanalda kişi başı sorgu yapmaz. Uygulama, ekranda olmayan bir pencerede biri yazmayı bırakınca artık süresiz olarak saniyede bir baştan çizilmiyor.

## 3.1.0 — 2026-12-21

**Öne çıkanlar:** internet yokken yakındaki telefonlar üzerinden mesajlaşma (**Yakındakiler**) ve **Güvendeyim** yoklaması; bas-konuş **telsiz kanalı**; sunucu listesinde sürükle-bırak sıralama ve **klasörler**.

- **Sunucu klasörleri:** soldaki sunucu listesi sürükle-bırakla sıralanır (fareyle hemen, telefonda basılı tutarak); bir sunucuyu ötekinin üstüne bırakınca klasör olur. Klasörün adı ve rengi (10 renk), daralt/aç; kapalı klasörde ilk dört sunucunun simgesi ve toplam okunmamış sayısı. **IRC ağları da aynı listede**, Magnup sunucularıyla karışık durur ve aynı klasöre girer. Sağ tık / uzun basma menüsü: Yukarı taşı, Aşağı taşı, Klasöre ekle…, Klasörü adlandır…, Klasörü dağıt; klavyede Alt+↑/↓, ekran okuyucuya özel eylemler. Düzen her cihazda ayrı saklanır; eski sıra korunur ([docs/SUNUCU-KLASORLERI.md](docs/SUNUCU-KLASORLERI.md)).
- **Yakındakiler:** internet ya da sunucu yokken aynı sunucunun üyeleriyle yakındaki telefonlar üzerinden mesajlaşma: aynı Wi-Fi ağı (Android ve Linux), Bluetooth ve Wi-Fi Direct (Android). Mesajlar telefondan telefona **elden ele** taşınır (72 saat, en çok 16 aktarma); internete ilk ulaşan telefon onları sunucuya teslim eder, sunucudaki **#yakındakiler** kanalında ve özel konuşmalarda "internetsiz iletildi" işaretiyle görünür. Her mesaj sunucunun verdiği kimlikle imzalı (sahte gönderen yok); özel mesajlar uçtan uca şifreli. Varsayılan kapalı; sunucuya ulaşılamayınca sohbetin üstünde önerilir. Google kütüphanesi yok, yalnızca Android'in kendi API'leri. Web uygulamasında yok (tarayıcı sınırı) ([docs/YAKINDAKILER.md](docs/YAKINDAKILER.md)).
- **Güvendeyim:** sunucu sahibi ve yöneticiler bir "Güvende misiniz?" yoklaması başlatır; üyeler tek dokunuşla **Güvendeyim** ya da **Yardım lazım** der (kısa not, isteğe bağlı yaklaşık ya da tam konum; konumu yalnızca yöneticiler görür). Canlı sayılar, yanıtlamayanlar; panelde yeni **Güvendeyim** sayfası. İnternet yokken yanıtlar Yakındakiler ile taşınır ve sonradan yoklamaya sayılır.
- **Protokol:** §32 (`nearby.*`, `safety.*`, cihazlar arası çerçeveler); veritabanı şeması 30.
- **Telsiz kanalı:** kanal açarken yeni tür **Telsiz** (uygulamada ve panelde). Büyük düğmeyi basılı tut, konuş, bırak: ses kanaldakilere gider ve sırayla çalar. Bir anda tek kişi konuşur; biri konuşurken herkesin düğmesi kilitli ("Deniz konuşuyor…"), en çok 60 saniye. Bilgisayarda Boşluk tuşuyla. "Otomatik çal" açıkken yeni sesler kendiliğinden çalar; Android'de arka planda da ("Telsiz: #kanal" bildirimi, Durdur düğmesi; çalarken diğer uygulamaların sesi kısılır). **Kaçırdıkların: N ses · Hepsini çal.** Sesler 5 dakika sonra dosyalarıyla silinir; kanal ayarından 1 saat – 7 gün ya da süresiz. Konuşma izni rollerdeki **Konuşma** iznine bağlı (varsayılan herkes; kanalda kısıtlanabilir); moderatörler konuşanı **Kes**ebilir ([docs/TELSIZ.md](docs/TELSIZ.md)).
- **Protokol:** `ptt.state`, `ptt.talk`, `ptt.release`, `ptt.send`, `ptt.cut`, olay `ptt.floor`; kanal türü `ptt` ve `Channel.ptt_ttl`; telsiz kanalına `msg.send` reddedilir (PROTOCOL §33). Veritabanı şeması 31 (`ptt_channels`).
- **Yakındakiler güvenliği:** bağlantıda her taraf rastgele bir sayıyı cihaz anahtarıyla imzalar; başkasının kimliğini (sertifikasını) gösteren biri yakındakiler listesine giremez, başkasının bağlantısını düşürtemez. Adlar yalnızca aynı sunucunun üyesi olduğunu kanıtlayan cihazlara gider; Wi-Fi işaretleri sunucu kimliği yerine her gün değişen bir etiket taşır (PROTOCOL §32.4, konuşma sürüm 2).
- **Yakındakiler teslimi:** sunucunun kuralları internetsiz gelen mesajlara da uygulanır: doğrulama düzeyi, #yakındakiler'de susturma ve yavaş mod, kişi başına sınır (`verification`, `muted`, `slow`, `limit`); kimlik yalnızca doğrulanmış hesaplara verilir. Sunucunun hata verdiği mesajlar yenilerin önünü kesmez: beklenip yeniden denenir, sayısı ekranda yazar.
- **Telsiz:** arama sürerken yeni sesler çalmaz, arama bitince kuyruk kaldığı yerden sürer; kendi sesin gönderilirken yeniden basınca "Önceki sesin gönderiliyor…" yazar; süre "süresiz" yapılınca yalnız seslerin süresi kalkar.

## 3.0.0 — 2026-12-21

**Öne çıkanlar:** Magnup özgür yazılım (AGPL-3.0); kanaldaki mesajları toplu silme; dört kişilik okey ve 101 turnuvaları; damada saat ve ön hamle; 101 yöresel kuralları; topluluk oyunları uygulamanın içinde; kullanıcı adı yazmadan passkey; IRC istemci sertifikası ve SASL EXTERNAL; Android'de ekran paylaşımı ve telefon sesi; sunucu çok daha akıcı.

- **Lisans:** Magnup özgür yazılım oldu: sunucu, uygulamalar, panel ve site **AGPL-3.0**; bot ve oyun
  SDK'ları **MIT**; protokol ve belgeler **CC BY 4.0**. "Magnup" adı ve logosu lisansın dışında.
  Sitede [/license](/license) ve kaynak kodu arşivi; uygulamada Ayarlar → Hakkında'da lisans ve
  "Kaynak kodu"; panelin altında aynı bağlantılar. Sunucuda yeni ayar `source_url`.
- **IRC:** irc.ayna.org (TLS 6697) önerilen ağların ilk sırasında.
- **Yol haritası** yeniden düzenlendi ([docs/YOL-HARITASI.md](docs/YOL-HARITASI.md), sitede Yol haritası bölümü).
- **Mesajları toplu silme:** kanalın tamamı, son N mesaj ya da son X saat, bir kişinin mesajları (bu kanalda ya da bütün kanallarda), tarih aralığı. Yeni rol izni **Toplu mesaj silme** (varsayılan yalnız yöneticiler); kanalda iz bırakılıp bırakılmayacağı panelde ayarlanır; dosyalar da silinir; sunucuyu takmadan parça parça ([docs/TOPLU-SILME.md](docs/TOPLU-SILME.md)).
- **IRC istemci sertifikası (CertFP):** ağ ayarlarında **İstemci sertifikası**: oluştur (ECDSA
  P-256), içe aktar (PEM; irssi/WeeChat/HexChat'in tek `.pem` dosyası olur) ya da kaldır; SHA-256
  ve SHA-512 parmak izi kopyalama düğmeleriyle. Özel anahtar anahtarlıkta saklanır; sertifika
  yalnız TLS bağlantıda gönderilir. [Kılavuz](docs/IRC-SERTIFIKA.md).
- **SASL EXTERNAL:** hesap girişi artık **Yok / Parola / Sertifika**; sertifikayla NickServ
  parolası yazmadan giriş. SASL hataları (902–908) Türkçe ve nedeniyle; bağlantı hesapsız sürer.
- **Sertifikayla /oper:** sertifika varken parolasız `/oper ad` çalışır (InspIRCd 3 için yer tutucu
  parola eklenir). "No O-lines for your host" (491) ve 464 için Türkçe açıklama: oper kaydına
  eklenecek adresin ve sertifika parmak izin.
- **Topluluk oyunları Linux'ta uygulamanın içinde:** oyun sayfası artık masaüstünde de oyun ekranında
  açılır (WebKitGTK; Android'deki gibi). Yalnızca oyunun kendi sitesi görünümde açılır, başka
  bağlantılar tarayıcıda; üst şeritte geri, yenile ve "Tarayıcıda aç". `.deb` paketi
  `libwebkit2gtk-4.1-0` paketini de kurar.
- **Kullanıcı adı yazmadan passkey ile giriş:** giriş ekranında ad alanı boşken "Passkey ile giriş
  yap" telefonun ya da tarayıcının bu sunucu için sakladığı passkey'leri gösterir. Panelde passkey'ler
  ad alanının öneri listesinde de çıkar. Yeni eklenen passkey'ler bunun için hazırlanır; adla giriş
  de sürer.
- **Android'de ekran paylaşımı ve telefonun sesi:** sesli odada ekranını telefondan da paylaşabilirsin.
  Android 10 ve sonrasında "Telefon sesiyle" seçilirse izin veren uygulamaların sesi (video, oyun,
  müzik) de gider; mikrofonunla aynı ses parçasındadır. Bazı uygulamalar (ör. Netflix) izin vermez.
- **Lua betikleri:** `magnup.on("message", f, {bots = true})` ile botların kanal mesajları da gelir
  (kendi botununkiler asla; bot zincirinde en çok iki halka, konuşma başına dakikada 20 bot
  mesajı). Yeni `magnup.on("dm", f)` olayı: yalnızca betiğin kendi botuna yazılan özel mesajlar,
  `m:reply` ile özelden cevap; kişiler arası ve şifreli özel mesajlar asla. Panelde "Dene"
  özel mesajı da dener.
- **Sunucu akıcılığı:** "yazıyor", anket oyları ve sistem satırları okuma izni olmayan botlara
  gitmez. Mesaj saklama süresi ve süreli mesaj silmeleri zaman dizinli, 200'lük parçalar hâlinde
  ve veritabanı kilidini parçalar arasında bırakarak çalışır (en uzun bekleme 4,8 sn → 0,06 sn).
  2 000 kişilik kanala mesaj 372 → 1 ms, arama 116 → 5 ms; giriş verisi istek iş parçacığının
  dışında, kilidi kısa aralıklarla bırakarak hazırlanır (bekleme 0,9 sn → 0,03 sn). Dakika işleri üst üste binmez; yedek ve betik zamanlayıcıları ayrı
  çalışır. Okunmamış sayısı en çok 1000. Veritabanı şeması 28 (yalnız dizinler). Ayrıntı:
  [PERFORMANS.md](docs/PERFORMANS.md).
- **Okey ve 101 okeyle turnuva:** dörtlü masalarla üç biçim: **masa elemesi** (her masadan ilk
  iki üst tura, dört kişi kalınca final masası), **puan ligi** (masalar her tur karışır, aynı
  kişilerle olabildiğince az oturulur) ve **İsviçre usulü masalar** (puanı yakınlar bir
  masada). Sıralama puanı 3, 2, 1, 0; boş koltuğa, gelmeyenin ve çekilenin yerine bilgisayar
  oturur. Uygulamada masa kartlarıyla tur görünümü, panelde masa sonucu girme.
- **Damada satranç saati ve ön hamle:** satrançtaki süre seçenekleri (yeni: 5+3, damada
  varsayılan), süresi biten kaybeder; sıra rakipteyken ön hamle, sıra gelince kurallara
  uyuyorsa oynanır.
- **101 okey masa kuralları** (masa açılırken, varsayılan kapalı): eşli 101, okeyi gerçek taşla
  değiştirme, katlamalı açma, göstergeyi gösterme (−101). Bilgisayar oyuncular hepsini oynar.
- **Okeyde birkaç el:** 2, 4, 6 ya da 8 el; dağıtan döner, en yüksek toplam kazanır.

## 2.0.0 — 2026-12-21

**Öne çıkanlar:** sunucu keşfi, otomatik moderasyon, rol ödülleri ve karşılama akışı; pişti, batak,
King, 101 okey ve dama; turnuvalar; bot mağazası ve Lua betikleri; süreli mesajlar, passkey ve mesaj
saklama süresi; masaüstünde tek tıkla güncelleme; tüm adresler İngilizce.

### Uygulama
- **Güncelleme bildirimi (Linux):** yeni sürüm çıkınca sol altta kart; "Güncelle" paketi indirir,
  doğrular ve kurar, uygulama yeniden açılır. Ayarlar → Hakkında'dan elle de denetlenir.
- IRC: yukarı kaydırınca 500 satırdan eski geçmiş yüklenir; `/oper ad` (parolasız oper girişi).
- İlk açılışta ekrana göre daha geniş pencere; son boyut hatırlanır.
- Bot "yanıt vermedi" satırında **Tekrar dene**; satrançta "Ön hamle" yazısı; tekrarlarda kimin
  terk ettiği; telefonda daha büyük okey araçları.

### Adresler (karar 0048)
- Site: `/install`, `/download/`, `/protocol`, `/game-api`, `/encryption`, `/bots`, `/changelog`,
  `/privacy`. Sunucu: `/setup`, `/dashboard`, `/invite/KOD`. Yönetim paneli sayfaları İngilizce
  (`#overview`, `#users` …). **Eski Türkçe adresler kaldırıldı.**

### Topluluk
- **Sunucu keşfi:** chat.magnup.com'da merkezi liste. Sahip panelde **Keşif** sayfasından kategori,
  dil, etiket ve kısa tanıtımla katılır; uygulamada **Sunucu keşfet** (arama, kategori, dil,
  sıralama, Katıl, Şikâyet et); sitede [/servers](/servers).
- **Otomatik moderasyon** (kapalı gelir): küfür süzgeci, davet ve reklam bağlantıları, kanal başına
  bağlantı yasağı, yeni üye bekleme süresi, toplu anma, tekrar/seri mesaj, büyük harf. Engelle, özel
  mesajla uyar, süreli sustur, moderatörlere haber ver; muaf roller ve kanallar.
- **Rol ödülleri:** mesaj sayısı, oyun puanı, üyelik süresi ya da ses süresiyle kendiliğinden rol.
- **Karşılama akışı:** kurallar, ilgi alanı rolleri, tanışma kanalı, karşılama mesajı.
- **Tekrarlayan etkinlikler** (günlük, haftalık, aylık), **mesaj kalıpları** (kişisel ve sunucu,
  `/kalıp`).
- Ses: gürültü engelleme, yankı engelleme, otomatik ses düzeyi; tarayıcıda ekran paylaşımında ses.

### Oyunlar
- **Pişti** (2 kişi ya da 4 kişi eşli, 101/151), **Batak** (ihaleli ya da koz, tekli ya da eşli,
  4/8/12 el), **King** (20 el, 6 ceza + koz): kurallar sunucuda, bilgisayar oyuncular, çizim kartlar,
  tek ortak masa ekranı, tekrar izleme.
- **101 okey:** seriden ya da çiftten açma, işleme, cezalar, 1/3/5/7 el, puan tablosu.
- **Dama (Türk daması):** zorunlu ve en çok taş alan hamle, uçan dama, beraberlik kuralları.
- **Turnuvalar:** eleme, lig ve İsviçre usulü; masalar kendiliğinden açılır, gelmeyen hükmen
  kaybeder, kazanana ödül rolü, kanala duyuru. Uygulamada **Turnuvalar** sekmesi, panelde yönetim.
- **Oyuna çağır** (profil kartı ve kişi menüsü), ayrı **izleyici sohbeti**, masada daha açık ses
  düğmeleri ve konuşan göstergesi.

### Botlar ve geliştiriciler
- **Bot mağazası:** tek tıkla açılan hazır botlar: Seviye, Haber Beslemesi (RSS/Atom), Duyuru
  Zamanlayıcı, Çekiliş ve Kura, Moderasyon Yardımcısı, Sayaç ve İstatistik.
- **Topluluk kataloğu:** geliştiriciler botlarını dizine gönderir, sahipler yetkileri görerek kurar
  ("üçüncü taraf" etiketiyle).
- **Lua betikleri:** yalnızca sunucu sahibi; kapalı kutuda (bellek, süre ve çağrı sınırları).
  Belge: [/lua](/lua).
- **Bot yetkileri:** 11 kapsam (mesaj okuma kanal kanal sınırlanabilir); panelde Yetkiler penceresi.

### Güvenlik ve gizlilik
- **Süreli mesajlar:** özel mesajlarda ve kanallarda 5 dakika, 1 saat, 1 gün ya da 1 hafta.
- **Passkey:** web uygulamasında, panelde ve Android'de parolasız giriş ya da iki adımlı kod yerine.
- **Mesaj saklama süresi:** panelde Saklama sayfası (varsayılan süresiz; kanal başına ayar).
- Şifreli mesaj açılamazsa gönderenin cihazından kendiliğinden yeniden istenir; Android'de QR ile
  güvenlik numarası doğrulama.

### Sunucu
- Veritabanı şeması 26 (1.6'dan otomatik yükseltilir; güncelleme betiği önce yedek alır).
- Yeni yapılandırma: `[directory]` (yalnız merkezi liste için), `[bots] allow_private_hosts`
  (geliştirme).

## 1.6.0 — 2026-12-20

**Öne çıkanlar:** Discord gibi `/` komutları ve bot komutları; bot mesajlarında kart, düğme ve menü;
AzuraCast/Discord/Slack webhook'ları; Signal tarzı ileri gizlilik ve şifreli dosyalar; IRC operatör
paneli; yeni paket adları.

- **Komutlar:** `/` menüsü, 20 yerleşik komut (zar, yazı-tura, anket, oyun, hatırlat, yavaş mod,
  temizle, süreli yasak …); panelde Komutlar sayfası.
- **Botlar:** komut kaydı, etkileşimler, "yalnızca sen görüyorsun" yanıtları, kartlar, düğmeler,
  seçim menüleri; Python ve JavaScript kütüphaneleri; TR+EN geliştirici belgesi; testli örnek botlar.
- **Webhook'lar:** AzuraCast "şimdi çalıyor" kartı (kapak resmiyle), Discord ve Slack biçimleri.
- **Şifreleme:** cihaz başına X3DH + Double Ratchet, şifreli dosya/resim/sesli mesaj, şifreli geçmiş
  yedeği, güvenlik numarası.
- **Oyunlar:** iki katlı okey ıstakası, satrançta ön hamle ve ok, tavlada geri al/onayla, tekrarlarda
  hamle listesi, çizim simgeler, Android'de topluluk oyunları uygulamanın içinde.
- **IRC:** `/oper`, operatör paneli ve komutları.
- Canlı duyuru şeridi, ses süresi istatistiği, panelde "Gelişmiş" düğmesi.
- Paketler: `magnup_server`, `magnup_client`, `magnup_site`.

## 1.5.0 — 2026-12-20

**Öne çıkanlar:** oyun uyarıları, sunucu kimliği (logo, afiş, renk), baştan yapılmış yönetim paneli.

- Biri masana oturunca, oyun başlayınca, sıra sana gelince her sayfada şerit, ses ve bildirim;
  uygulama kapalıyken telefona bildirim; "Masan bekliyor" göstergesi.
- Sunucu logosu, afişi, rengi, açıklaması ve karşılama metni (Discord gibi).
- Panel: grafikli genel bakış, kullanıcı arama/ayrıntı/askıya alma, etkinlikler, radyo, duyurular,
  dosyalar, yedekler, sistem ve günlükler.

## 1.4.1 — 2026-12-20

- magnup.com baştan güncellendi (TR+EN), telefonda kurulum sihirbazı ve boş ekran iyileştirmeleri,
  detay kontrol listesi.
- Düzeltme: girişte etkinlikler, radyo ve gelen kutusu sayısı okunmuyordu.

## 1.4.0 — 2026-12-20

**Öne çıkanlar:** profesyonel oyunlar.

- Gerçekçi tavla, satranç ve okey masaları; oyun odası (sohbet, tepki, ses); oyun saati; puan,
  rütbe ve lig; tekrar izleme; yeni lobi; panelde Oyunlar bölümü.

## 1.3.0 — 2026-12-19

**Öne çıkanlar:** ana sayfa, etkinlikler, radyo, oyunlar ve uçtan uca şifreleme.

- Ana sayfa ve gelen kutusu; etkinlikler (katılım yanıtları); sunucu radyosu.
- İlk oyunlar (tavla, satranç, okey) ve dış geliştiriciler için Oyun API'si.
- Simulcast (bağlantıya göre görüntü kalitesi); IRC'de profil resmi.
- Özel mesajlarda uçtan uca şifreleme; cihazdaki geçmişin şifrelenmesi.

## 1.2.0 — 2026-12-19

- Arama kabul/ret, arama izni, engelleme, profil görselleri, kanal yazma izinleri, ekran paylaşımı,
  görsel penceresi, tepkiler; Android çökmesi düzeltildi.

## 1.1.0 — 2026-12-19

- Kararlı ses ve görüntü, profesyonel mobil arayüz, kanal düzenleme ve iz bırakmadan silme,
  e-posta doğrulaması ayarı, varsayılan kanallar, yeni üye tanıtımı.

## 1.0.0 — 2026-12-19

**İlk kararlı sürüm.**

- Web istemcisi ve Android uygulaması; telefon bildirimleri (push.magnup.com).
- İzinler ve roller, kanal kategorileri, denetim kaydı, KVKK araçları (veri indirme, hesap silme),
  bas-konuş.
