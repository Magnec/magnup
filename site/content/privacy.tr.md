# Gizlilik ve Kişisel Verilerin Korunması

Son güncelleme: {{c:updated}}

Bu metin; magnup.com sitesinin, resmi Magnup sunucusunun (chat.magnup.com), web uygulamasının
(app.magnup.com) ve bildirim ağ geçidinin (push.magnup.com) hangi kişisel verileri, neden ve ne
kadar süre işlediğini 6698 sayılı Kişisel Verilerin Korunması Kanunu (KVKK) çerçevesinde açıklar.

## Veri sorumlusu

- **Unvan:** {{c:legal_name}} ("{{c:trade_name}}")
- **Adres:** {{c:address}}
- **MERSİS:** {{c:mersis}}
- **KEP:** {{c:kep}}
- **E-posta:** {{c:email_privacy}}

## Hangi sunucu, kimin sorumluluğu?

Magnup'ta herkes kendi sunucusunu kurabilir. **Bu metin yalnızca yukarıdaki resmi hizmetler için
geçerlidir.** Başka bir Magnup sunucusuna bağlandığında verilerinden o sunucuyu işleten kişi ya da
kurum sorumludur; o sunucunun kurallarına ve gizlilik metnine bakmalısın. Magnec o sunuculardaki
verilere erişemez.

## Hangi verileri işliyoruz?

**Resmi sunucuda (chat.magnup.com):**

- **Hesap:** kullanıcı adı, e-posta adresi, parolanın geri döndürülemez özeti (argon2id; parolanın
  kendisi saklanmaz), hesabın oluşturulma zamanı.
- **Profil:** görünen ad, "hakkımda" yazısı, avatar, durum mesajı; yalnızca sen eklersen.
- **İçerik:** kanallara ve özel mesajlara yazdıkların, yüklediğin dosyalar, tepkiler, okundu
  bilgisi, anketler, etkinlikler ve katılım cevapların, forum gönderileri.
- **Oturumlar:** giriş yaptığın cihazların adı, son görülme zamanı ve oturumun en son kullanıldığı
  IP adresi. Oturum anahtarları yalnızca özet olarak saklanır.
- **Güvenlik:** iki adımlı giriş açtıysan doğrulama anahtarı ve kurtarma kodlarının özetleri;
  passkey eklediysen passkey'in açık anahtarı (parmak izin ya da yüzün sunucuya hiç gelmez);
  yöneticilerin yaptığı işlemlerin denetim kaydı; gönderdiğin şikâyetler.
- **Sesli ve görüntülü odalar, aramalar:** ses ve görüntü yalnızca anlık iletilir, **kaydedilmez**.
  Birebir aramaların kaydı (kim aradı, ne zaman, ne kadar sürdü) iki kişinin özel konuşmasına not
  olarak yazılır.
- **Bildirimler:** telefonunun ya da Windows bilgisayarının bildirim adresi (Google FCM jetonu,
  UnifiedPush adresi ya da Windows bildirim kanalı) ve bildirim bekleyen mesajların numaraları.
  Bekleyen mesajlar en çok 24 saat kuyrukta durur.
- **Oyunlar:** biten oyunların sonucu, oyuncuları, süresi ve puan değişimi; tekrar izleme kaydı
  (hamleler ve tahtanın izleyiciye görünen hali; gizli eller yalnızca oyun bitince kazananınki);
  her oyundaki puanın ve istatistiklerin. Masa sohbeti yalnızca masa açıkken bellekte durur ve
  kaydedilmez.
- **Uçtan uca şifreleme:** şifrelemeyi açtıysan açık anahtarların, özel anahtarının kurtarma
  şifrenle kilitlenmiş kopyası ve (açtıysan) şifreli geçmiş yedeğin. Sunucu kurtarma şifreni
  görmez; kopyayı ve yedeği açamaz. Şifreli kapalı kanallarda üyelerin cihazlarına giden kanal
  anahtarları da şifreli olarak, cihaz alana kadar sunucuda bekler; sunucu bunları açamaz.
- **Kaydedilenler ve kanal tercihleri:** kaydettiğin mesajların numaraları (mesajın kopyası değil;
  şifreli mesajlar hiç gitmez) ve gizlediğin kanallar, bütün cihazlarında aynı görünsün diye
  sunucuda saklanır.
- **Yakındakiler:** internetsiz mesajlaşma için cihazının yakındakiler anahtarına sunucunun
  verdiği 30 günlük sertifika. İnternetsiz iletilen mesajlar telefonlar arasında taşınır.
- **IRC'de profil resmi:** "IRC ağlarında da paylaş" açıksa profil resmin resmi sunucuda saklanır;
  IRC'de yalnızca kısa bir kimliği paylaşılır.
- **Sunucu dizini ve topluluk kataloğu:** resmi sunucu, herkese açık Magnup sunucularının listesini
  ve bot kataloğunu da tutar. Listeye katılan sunucunun adı, adresi, açıklaması ve üye sayıları;
  kataloğa gönderilen botun bilgileri herkese açıktır. Bir sunucuyu şikâyet edenin ve kataloğa
  bot gönderenin IP adresi, kötüye kullanımı önlemek için kayıtla birlikte saklanır.
- **Destek merkezi:** bir işletme destek alanı açtıysa müşterilerinin adı, e-postası, telefonu,
  yazışmaları, gönderdikleri dosyalar ve değerlendirmeleri o alanda saklanır; yalnızca alanın üyeleri görür.
  Ne kadar saklanacağını işletme seçer; bir müşterinin verisini indirebilir ya da silebilir. İşletme yapay zekâ
  yardımcısını açtıysa yazışma, işletmenin seçtiği yapay zekâ servisine gönderilir. Bu verilerin
  sorumlusu işletmedir.
- **Köprüler:** sunucu açtıysa ve sen kendi hesabını bağladıysan o hesabın oturumu (şifreli olarak)
  ve sohbetlerinin son mesajları saklanır; bağlantıyı kaldırınca silinir.
- **Teknik kayıtlar:** sunucunun hata ve işletim kayıtları. Kötüye kullanımı önlemek için giriş
  denemeleri IP adresine göre bellekte kısa süre sayılır ve diske yazılmaz.

**magnup.com sitesinde:** çerez yok, analiz ya da reklam aracı yok. Web sunucusu ziyaret kaydı
tutmaz. Yalnızca dil tercihin tarayıcında saklanır. Durum sayfası resmi hizmetleri senin
tarayıcından yoklar; indirme bölümü indirme listesini okur.

**Bildirim ağ geçidinde (push.magnup.com):** Magnup sunucularının telefonlara ve Windows
bilgisayarlara gönderdiği uyandırma sinyallerini Google'a ve Microsoft'a iletir. Hiçbir şey
saklamaz; bildirim adresleri yalnızca hız sınırı için kısa süre bellekte tutulur.

## Şifreleme

Bağlantılar her zaman şifrelidir: sohbet ve dosyalar TLS 1.3, ses ve görüntü DTLS-SRTP. İki taraf da
uçtan uca şifrelemeyi açtıysa **özel mesajların metni, dosyaları, resimleri ve sesli mesajları**
gönderenin cihazında şifrelenir ve sunucu tarafından okunamaz ([ayrıntılar](/encryption)).
Kapalı kanallarda kanal yöneticisi uçtan uca şifrelemeyi açabilir; o kanalın mesajları ve dosyaları
da aynı şekilde korunur. **Uçtan uca şifreli olmayanlar:** herkese açık kanalların ve şifreleme
açılmamış kanalların mesajları, tepkiler, okundu bilgisi, kimin kime ne zaman yazdığı, kanal üyelikleri
ve sesli/görüntülü görüşmeler (sunucu bunları kaydetmeden aktarır). Görüşme sırasında bağlantı
kalitesi (gecikme, kayıp) yalnız göstermek için ölçülür ve saklanmaz. Bunlar sunucuda
uçtan uca şifrelenmeden işlenir; sunucuyu işletenler teknik olarak erişebilir.

## Neden işliyoruz, hukuki sebebi ne?

| Amaç | Hukuki sebep (KVKK m.5) |
|---|---|
| Hesabını açmak, doğrulamak, girişini sağlamak | Sözleşmenin kurulması ve ifası |
| Mesajlarını, dosyalarını, görüşmelerini iletmek ve saklamak | Sözleşmenin kurulması ve ifası |
| Bildirim göndermek | Sözleşmenin ifası; bildirimleri uygulamadan kapatabilirsin |
| Hizmeti güvenli tutmak, kötüye kullanımı ve saldırıları önlemek | Meşru menfaat |
| Şikâyetleri incelemek, kurallara aykırı içeriği kaldırmak | Meşru menfaat |
| Yetkili makamların hukuka uygun taleplerini karşılamak | Kanuni yükümlülük |

Verilerin **satılmaz, reklam ya da profil çıkarma için kullanılmaz.** Uygulamalar kullanım verisi
(telemetri) göndermez.

## Kimlere aktarılıyor?

Hizmetin çalışması için şu taraflar devreye girer:

- **Barındırma:** resmi sunucu ve site {{c:hosting}} veri merkezinde çalışır. Veriler orada saklanır.
- **E-posta:** doğrulama ve parola sıfırlama e-postaları, adresinin bağlı olduğu e-posta
  sağlayıcısına (ör. Gmail, Outlook) teslim edilir.
- **Google Firebase Cloud Messaging:** Google servisli Android telefonlara bildirim için.
- **Microsoft Windows Bildirim Servisi (WNS):** Windows uygulamasına bildirim için.
- **UnifiedPush dağıtıcısı:** Google'sız telefonlarda senin seçtiğin dağıtıcı (ör. ntfy).
- **Let's Encrypt:** güvenlik sertifikası için; yalnızca alan adını görür.

Mesaj bildirimleri **içerik taşımaz**: Google'a, Microsoft'a ya da dağıtıcıya yalnızca bildirim
adresi ve "uyan" sinyali gider; mesajı, göndereni ya da kanalı görmezler. Uygulama mesajı doğrudan
sunucudan alır. **Gelen arama** bildirimi, uygulama kapalıyken de çalabilmesi için arayanın
kullanıcı adını, görünen adını, sunucunun adresini ve aramanın sesli mi görüntülü mü olduğunu
taşır.

**Yurt dışına aktarım:** barındırma Almanya'da, bildirim servisleri ABD merkezli şirketlerdedir.
Bu aktarımlar KVKK m.9'daki şartlara uygun olarak yapılır. Bildirimleri uygulamanın ayarlarından
kapatabilirsin; o zaman bildirim servisine hiçbir şey gitmez.

## Ne kadar süre saklanıyor?

- **Hesap ve içerik:** hesabını silene kadar. Sunucu sahibi kanallar için bir saklama süresi
  seçtiyse (30 gün, 90 gün, 1 yıl) mesajlar o sürenin sonunda silinir. Süreli mesajlar süre
  dolunca dosyalarıyla birlikte silinir.
- **Hesap silme:** uygulamada *Hesabım → Hesabını sil*. Hesap 7 gün sonra silinir; bu sürede
  giriş yaparsan iptal olur. Kanal mesajların istersen silinir, istemezsen "Silinmiş kullanıcı"
  adıyla kalır.
- **Silinen mesajlar:** içerik hemen kaldırılır.
- **Bekleyen bildirimler:** en çok 24 saat.
- **Denetim kaydı:** 90 gün.
- **Veritabanı yedekleri:** gece alınır, 14 gün tutulur; silinen veriler en geç bu sürenin sonunda
  yedeklerden de çıkar.
- Yasal saklama yükümlülükleri saklıdır.

## Uygulamalar

Masaüstü, Windows, Android ve tarayıcı uygulamaları kullanım verisi göndermez. Uygulama IRC
ağlarına doğrudan bağlanır; IRC geçmişi yalnızca kendi cihazında, anahtarlık varsa şifreli
(AES-256-GCM) saklanır. Parolalar, oturum anahtarları ve şifreleme anahtarın işletim sisteminin
anahtarlığında, anahtarlık yoksa (ör. tarayıcıda) uygulamanın kendi deposunda tutulur. Radyo
dinlerken yayın doğrudan radyo istasyonundan gelir; istasyon IP adresini görür. Mesajdaki resim
bağlantılarının ve YouTube kartlarının önizlemesini uygulama doğrudan o siteden alır; o site IP
adresini görür (önizlemeler ayarlardan kapatılabilir). Topluluk
oyunları ve botlar başka geliştiricilerin hizmetleridir; onların koşulları geçerlidir.

## Hakların

KVKK m.11 uyarınca verilerinin işlenip işlenmediğini öğrenme, işlenmişse bilgi isteme, işlenme
amacını ve amacına uygun kullanılıp kullanılmadığını öğrenme, aktarıldığı üçüncü kişileri bilme,
eksik ya da yanlışsa düzeltilmesini, silinmesini ya da yok edilmesini isteme, bu işlemlerin
aktarıldığı kişilere bildirilmesini isteme, otomatik sistemlerle analiz sonucuna itiraz etme ve
zarara uğradıysan giderilmesini talep etme hakların vardır.

Birçoğunu uygulamadan kendin kullanabilirsin:

- **Verilerinin kopyası:** *Hesabım → Verilerimi indir* (profilin, mesajların, özel konuşmaların ve
  dosyaların tek bir ZIP dosyasında).
- **Düzeltme:** profilini uygulamadan değiştirebilirsin; diğer düzeltmeler için bize yaz.
- **Silme:** *Hesabım → Hesabını sil*.

Diğer başvurular için {{c:email_privacy}} adresine kayıtlı e-posta adresinden yazabilir, ya da
{{c:address}} adresine yazılı olarak ya da {{c:kep}} KEP adresine başvurabilirsin. Başvurun en geç
30 gün içinde ücretsiz sonuçlandırılır. Cevaptan memnun kalmazsan Kişisel Verileri Koruma Kurulu'na
şikâyette bulunabilirsin.

## Çocuklar

Resmi sunucu 13 yaşından küçükler için değildir. 18 yaşından küçüksen hesap açmadan önce velinin
onayını almalısın.

## Değişiklikler

Bu metni değiştirirsek güncel halini bu sayfada yayımlar, önemli değişiklikleri resmi sunucuda
duyururuz.
