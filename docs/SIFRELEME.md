# Uçtan uca şifreleme (özel mesajlar)

Sürüm: 4.1.0 (yayımlanmadı) · Kararlar: [0043](kararlar/0043-tur-11-kapsami.md) (ilk aşama, 1.3),
[0047 §7](kararlar/0047-tur-15-komutlar-botlar-sifreleme.md) (ikinci aşama, 1.6),
[0048 §G](kararlar/0048-surum-2-0-kapsami.md) (QR, oturum onarımı, süreli mesajlar; 2.0 ·
ayrıntılar [GUVENLIK.md](GUVENLIK.md))

Magnup sunucularındaki **özel mesajlar**, iki taraf da şifrelemeyi açmışsa uçtan uca
şifrelenir. Mesaj gönderenin cihazında şifrelenir, alıcının cihazlarında açılır. Sunucu
(chat.magnup.com dahil) içeriği okuyamaz; yalnızca kimin kime ne zaman yazdığını görür.

1.6 ile gelenler: **dosyalar, resimler ve sesli mesajlar da şifreli**, **ileri gizlilik**
(her mesajda anahtar değişir), **şifreli geçmiş yedeği** ve **güvenlik numarası**.

## Kullanıcı için

- **Açmak:** bir özel konuşmanın üstündeki "Şifrelemeyi aç" bandından ya da
  Ayarlar → Gizlilik ve veriler → Uçtan uca şifreleme'den. Bir **kurtarma şifresi**
  belirlenir (en az 10 karakter).
- **Kilit simgesi:** konuşma başlığında yeşil kilit = mesajlar şifreli. Açık kilit = karşı
  taraf şifrelemeyi henüz açmadı; mesajlar eskisi gibi şifresiz gider. Kilide dokununca
  ayrıntılar açılır: ileri gizlilik açık mı, güvenlik numarası karşılaştırıldı mı.
- **Dosya, resim, sesli mesaj:** şifreli bir konuşmada gönderilen her ek cihazında
  şifrelenir. Resimler önce bulanık küçük bir önizlemeyle, sonra cihazda çözülünce net
  görünür. Dosyaya dokununca indirilir ve cihazda açılır (masaüstünde İndirilenler
  klasörüne kaydedilir).
- **İleri gizlilik:** iki tarafın da tüm cihazları 1.6 ya da sonrasındaysa kendiliğinden
  açıktır. Biri hâlâ eski bir uygulama kullanıyorsa konuşma ilk aşama şifrelemeyle sürer;
  kilide dokununca "ilk aşama: eski sürüm bir cihaz var" yazar. Eski uygulama güncellenince
  (ya da 60 gün kullanılmayınca) ileri gizlilik açılır.
- **Güvenlik numarası:** kilit → "Güvenlik numarası". 60 haneli numara ve bir QR kod çıkar.
  Karşındaki de kendi ekranında aynı numarayı görmeli; yüz yüze ya da telefonda
  karşılaştırın. Aynıysa "Doğrulandı olarak işaretle". **Android'de** (2.0) "QR kodu tara"
  ile onun ekranındaki QR kamerayla okutulur; tutarsa doğrulama kendiliğinden işaretlenir. Doğrulanan kişinin başlığında kilidin
  yanında rozet görünür. Yeni bir cihaz eklemek numarayı değiştirmez; numara yalnızca biri
  şifreleme anahtarını yeniden oluşturursa ("Şifremi unuttum") değişir.
- **Numara değişince:** konuşmaya "güvenlik numarası değişti" satırı düşer. O kişiyi
  doğrulamışsan konuşmanın üstünde sarı bir uyarı çıkar ve doğrulama kalkar: yeniden
  karşılaştır. Bu, karşındakinin yeni bir anahtar oluşturduğu ya da birinin araya girmeye
  çalıştığı anlamına gelebilir.
- **Yeni cihaz:** aynı hesapla girince "Kilidi aç" bandı çıkar. Kurtarma şifresi girilince
  cihaz kendi anahtarlarını alır, **şifreli geçmiş yedeği** kendiliğinden geri yüklenir ve
  eski mesajlar açılır. Yedekte olmayan bir mesaj "bu cihaz eklenmeden önce gönderilmiş"
  diye görünür; Ayarlar → Uçtan uca şifreleme → "Geçmişi geri yükle" ile yeniden denenebilir.
- **Şifreli geçmiş yedeği:** Ayarlar → Uçtan uca şifreleme'de açılıp kapatılır (varsayılan
  açık). Kapatınca sunucudaki yedek silinir; o zaman yeni bir cihaz eski mesajları göremez.
- **Şifreyi unutmak:** "Şifremi unuttum: yeni anahtar oluştur" yeni bir anahtar üretir.
  Eski şifreli mesajlar ve yedek **bir daha açılamaz**; konuştuğun herkes "güvenlik
  numarası değişti" görür. Kimse (Magnup ekibi, sunucu yöneticisi) kurtarma şifresini
  sıfırlayamaz.
- **Açılamayan mesaj** (2.0): satırda "Bu mesaj açılamadı, yeniden isteniyor…" yazar;
  gönderenin cihazı mesajı yeni bir oturumla yeniden gönderir ve mesaj açılır
  (aşağıda "Oturum onarımı").
- **Süreli mesajlar** (2.0): şifreli konuşmada da çalışır; süre dolunca mesaj sunucudan,
  cihazların şifreli deposundan ve şifreli geçmiş yedeğinden silinir.
- **Kurtarma şifresini değiştirmek:** Ayarlar'dan. Anahtar aynı kalır, eski mesajlar ve
  yedek okunmaya devam eder.

## Neler şifrelenir, neler şifrelenmez (1.6.0)

| Şifrelenir | Şifrelenmez |
|---|---|
| Özel mesajların metni (konu dizisi yanıtları dahil), düzenlemeleri | Kanal mesajları (kanallar herkese açık ya da çok kişilik) |
| Özel mesajlardaki dosyalar, resimler, sesli mesajlar: içerik, ad, tür, boyut, önizleme, sesli mesajın süresi | Tepkiler, okundu bilgisi, kimin kime yazdığı, zaman |
| Şifreli geçmiş yedeği | Şifreli bir ekin sunucudaki (şifreli) boyutu |
| | IRC ağlarındaki mesajlar (IRC'de karşılığı yok) |

Sunucu şifreli bir mesajı ne arayabilir ne iletebilir: "İlet" dendiğinde uygulama metni
yeni bir mesaj olarak gönderir (gittiği yer izin veriyorsa yeniden şifreli). Telefon
bildirimleri "🔒 Şifreli mesaj" yazar.

## Nasıl çalışır (teknik)

Kriptografi uygulamada, Dart `cryptography` paketiyle yapılır (X25519, Ed25519,
AES-256-GCM, HMAC-SHA256, HKDF-SHA256, SHA-512, Argon2id). Kendi yazdığımız bir şifreleme
ilkeli yok; X3DH ve Double Ratchet, Signal'in yayımladığı belgelere göre uygulanır.
Kod: `app/lib/core/e2ee_protocol.dart` (yapı taşları) ve `app/lib/core/e2ee.dart` (akış).

### Anahtarlar

| Anahtar | Ne | Nerede |
|---|---|---|
| Hesap tohumu | 32 rastgele bayt; tüm cihazlarda aynı | Cihazın anahtarlığında; kurtarma şifresiyle kilitli kopyası sunucuda |
| Hesap anahtarı (ilk aşama) | X25519, tohumdan | Açık yarısı sunucuda (`e2ee.keys`); 4.1'den beri hesap imza anahtarıyla imzalı (`ksig`) |
| Hesap imza anahtarı | Ed25519, `HKDF(tohum, "magnup-account-sign-v2")` | Açık yarısı sunucuda (`sign`); güvenlik numarası bundan |
| Geçmiş anahtarı | `HKDF(tohum, "magnup-history-v2")` | Yalnızca cihazlarda |
| Cihaz kimliği | X25519 (DH) + Ed25519 (imza), cihaz başına rastgele | Cihazda; açık yarıları sunucuda, hesap imza anahtarıyla imzalı (sertifika) |
| İmzalı ön anahtar | X25519, cihazın imza anahtarıyla imzalı; **haftalık** yenilenir, son 4'ü saklanır | Cihazda; açık yarısı sunucuda |
| Tek kullanımlık ön anahtarlar | X25519; sunucuda ~50 tane, 20'nin altına inince tamamlanır | Cihazda; açık yarıları sunucuda, her biri bir kez verilir |

Kimlik için iki ayrı anahtar (X25519 + Ed25519) seçildi, XEdDSA değil: `cryptography`
paketinde XEdDSA yok ve kendimiz yazmak istemedik. Cihaz sertifikası
`"magnup-device-v2" ‖ len(id) ‖ id ‖ IK ‖ SK` üzerine hesap imza anahtarının imzasıdır;
imzalı ön anahtar `"magnup-spk-v2" ‖ id (4 bayt) ‖ SPK` üzerine cihazın imzası. Uygulama,
sunucunun verdiği her cihazı bu iki imzayla denetler; tutmayan cihaz kullanılmaz. Böylece
sunucu birinin hesabına kendi cihazını ekleyemez (hesap imza anahtarı olmadan); hesap imza
anahtarının kendisini ise güvenlik numarası doğrular.

Her **oturum** (giriş) en çok bir cihazdır; oturum kapanınca cihazı da sunucudan silinir.
Bir hesabın en çok 10 cihazı olur; 11'incisi gelince en uzun süredir kullanılmayan düşer.

### Mesaj (ikinci aşama, `v: 2`)

1. Gönderen, alıcının ve kendi diğer cihazlarının listesini alır (`e2ee.devices`) ve
   imzaları denetler.
2. Oturumu olmayan her cihaz için tek kullanımlık ön anahtar ister (`e2ee.claim`) ve
   **X3DH** yapar: `DH1 = DH(IK_A, SPK_B)`, `DH2 = DH(EK_A, IK_B)`, `DH3 = DH(EK_A, SPK_B)`,
   `DH4 = DH(EK_A, OPK_B)` (varsa); `SK = HKDF(0xFF×32 ‖ DH1 ‖ DH2 ‖ DH3 ‖ DH4,
   tuz = 0×32, "MagnupX3DH")`. İlişkili veri: `"MagnupX3DH" ‖ IK_A ‖ IK_B ‖ cihaz kimlikleri`.
3. Mesajın gövdesi (`{t: metin, a?: ekler, vo?: sesli mesaj}` JSON) **bir kez**, yeni ve
   rastgele bir içerik anahtarıyla AES-256-GCM ile şifrelenir. Ek doğrulanmış veri:
   `"magnup-dm-v2|gönderen cihaz|gönderen|alıcı"`; böylece sunucu bir mesajı başka bir
   konuşmaya taşıyamaz.
4. 32 baytlık içerik anahtarı her hedef cihaz için o cihazla olan **Double Ratchet**
   oturumuyla ayrı ayrı şifrelenir (zarf). Ratchet: `KDF_RK = HKDF(dh, tuz = RK,
   "MagnupRatchet", 64)`, `KDF_CK: MK = HMAC(CK, 0x01), CK' = HMAC(CK, 0x02)`; mesaj
   anahtarından `HKDF(MK, "MagnupMessageKeys", 44)` ile AES-256-GCM anahtarı ve nonce;
   başlık (ratchet anahtarı, önceki zincir uzunluğu, numara) ek doğrulanmış veriye girer.
   Atlanan mesajlar için anahtarlar saklanır: bir adımda en çok 1000, oturum başına en çok
   2000 (en eskisi düşer).
5. Karşı taraftan cevap gelene kadar her zarf X3DH başlığını (`x`) taşır; ilk mesaj
   kaybolsa da sonraki oturumu kurar.

Gövdeyi bir kez şifreleyip yalnızca anahtarını cihaz başına şifrelemek, kararda yazan
"her cihaz için ayrı şifreleme"nin uygulanış biçimidir: içerik anahtarı her mesajda yenidir
ve yalnızca ratchet ile taşınır, güvenlik aynıdır; mesaj boyutu cihaz sayısıyla büyümez
(sunucu bir istekte en çok 64 KiB kabul eder).

```json
"extra": {"e2ee": {
  "v": 2, "d": "<gönderen cihaz>", "n": "<gövde nonce>", "c": "<gövde>",
  "e": {"<cihaz>": {"k": "<ratchet anahtarı>", "p": 0, "i": 3, "c": "<zarf>",
                    "x": {"ik": "...", "ek": "...", "s": 7, "o": 12}}}
}}
```

Alıcı cihaz kendi zarfını açar, içerik anahtarıyla gövdeyi çözer. Gönderenin cihazını
listeden bulur; ilk mesajda başlıktaki kimlik anahtarının listedeki (imzalı) anahtarla
aynı olduğunu denetler. Bir şey tutmazsa oturum değişmez (deneme kopya üzerinde yapılır).

Bir ratchet anahtarı yalnızca bir kez kullanılır. Bu yüzden her cihaz **açtığı mesajları**
kendi şifreli deposunda tutar (geçmiş yeniden yüklenince mesajlar oradan gelir);
gönderen cihaz da kendi gönderdiğini saklar. Depo: masaüstü ve Android'de uygulama
klasöründe, tarayıcıda localStorage'da; anahtarlıkta duran rastgele bir anahtarla
AES-256-GCM. Tarayıcıda en çok ~1,5 MB, diğerlerinde 16 MB tutulur (en eskiler düşer;
geçmiş yedeğinden geri gelir). Ratchet durumu, yeni anahtarlarla şifrelenmiş bir mesaj
sunucuya gitmeden önce diske yazılır.

### Ekler

Dosya cihazda yeni bir 256 bitlik anahtarla, 64 KiB'lık parçalar halinde AES-256-GCM ile
şifrelenir. Parça nonce'u `8 bayt rastgele önek ‖ parça no (4 bayt)`, ek doğrulanmış veri
`"magnup-file-v1" ‖ parça no ‖ son mu`; kesilmiş bir dosya reddedilir. Sunucuya yalnızca
şifreli bayt (`application/octet-stream`, adı `sifreli-….bin`) gider. Dosyanın anahtarı,
adı, türü, boyutu, resmin boyutları ve **küçük önizleme** (cihazda üretilen, en çok 32 px'lik
sıkıştırılmamış BMP; mesaj başına en çok dört) şifreli mesajın gövdesindedir. Sunucu
şifreli eklerden önizleme üretemez; uygulama önizlemeyi bulanıklaştırıp gösterir, resmi
indirip cihazda çözer. Sesli mesajın süresi ve dalga biçimi de gövdededir.

### Geçiş (ilk aşama, `v: 1`)

- 1.3 tarzı mesaj: `anahtar = HKDF-SHA256(X25519(benim özelim, onun açığı))`, metin
  AES-256-GCM. `extra.e2ee = {v: 1, n, c, k, r}`. 1.6 ilk aşamada da ekleri şifreler:
  ek ayrıntıları aynı anahtarla ayrı bir alanda (`a: {n, c}`, ek doğrulanmış veri
  `"magnup-dm-v1a|k|r"`); eski uygulamalar metni okur, eki açamaz.
- **v1 mesajlar her zaman açılır** (anahtar tohumdan gelir, ratchet yok); hiçbir kullanıcı
  eski mesajlarını kaybetmez.
- **v2 ne zaman kullanılır:** bu cihazın anahtarları varsa, her iki kişinin de imza anahtarı
  ve en az bir imzalı cihazı varsa ve sunucu iki taraf için de `legacy: false` diyorsa.
  `legacy`, kullanıcının son 60 gün içinde kullanılmış bir oturumunun 1.6 öncesi bir
  uygulama olduğunu söyler (sunucu bunu `e2ee.backup` çağrısında `v: 2` olup olmamasından
  anlar). Değilse v1 kullanılır ve kilit ayrıntısında belirtilir.
- 1.3–1.5'te şifrelemeyi açmış hesaplar ilk 1.6 açılışında imza anahtarlarını
  yayımlar (aynı tohumdan, kullanıcıya bir şey sorulmadan).
- 4.1'den beri v2'den v1'e düşüş sessiz değildir; ilk aşama anahtarı da imzayla
  doğrulanır (aşağıda "İlk aşama anahtarının imzası").

### İlk aşama anahtarının imzası ve uygulama denetimleri (4.1)

İlk aşama anahtarı (X25519) daha önce hiçbir imzayla bağlı değildi: sunucu `legacy`
bayrağıyla konuşmayı v1'e düşürüp kendi anahtarını verebilir, güvenlik numarası (imza
anahtarından) bunu göstermezdi. 4.1 ile:

- **İmza (`ksig`):** hesap imza anahtarı `"magnup-key-v1" ‖ X25519 açık anahtar (32 bayt)`
  üzerine imza atar. `e2ee.setup` bunu `ksig` ile gönderir; sunucu imza anahtarıyla
  doğrulamayanı reddeder, anahtar ya da imza anahtarı değişince eskisini siler.
  `e2ee.backup` (v: 2), `e2ee.keys`, `e2ee.devices`, `e2ee.key` olayı ve `nearby.roster`
  (`sign` ile birlikte) bunu verir. Önceki sürümlerle kurulmuş hesaplar imzayı ilk 4.1
  açılışında kendiliğinden ekler (aynı tohum). Sütun: `users.e2ee_ksig` (yoksa eklenir;
  ayrı şema numarası yok).
- **Sabitleme:** uygulama her kişi için kullandığı ilk aşama anahtarını cihazda saklar.
  Farklı bir anahtar ancak bilinen imza anahtarıyla geçerli `ksig` taşıyorsa ya da imza
  anahtarının kendisi değiştiyse (bu "güvenlik numarası değişti" diye gösterilir) yerine
  geçer. İmza anahtarı aynıyken gelen başka bir anahtar sunucunundur: kullanılmaz,
  konuşmaya bir kez "kullanılmadı" satırı düşer. Sunucu anahtarı yok derse (`null`)
  bilinen anahtar kullanılmaya devam eder; şifreleme kapatılamadığı için düz metne
  düşülmez. Kendi anahtarım sunucuda yoksa ama tohum cihazdaysa şifreleme açık kalır.
- **v2'den düşüş:** bir kişiyle v2 kullanıldıysa ve sunucu artık v1 gerektiriyorsa
  (eski uygulama, boş cihaz listesi, `legacy`): anahtar imzalıysa mesaj gider ve bir kez
  "ilk aşama, ileri gizlilik yok" satırı düşer. İmzasızsa (karşı taraf 4.1 öncesi) mesaj
  **gönderilmez**, uyarı çıkar; kullanıcı yeniden gönderirse o kişiyle v1 sürer. v2'ye
  dönülünce düşüş yeniden uyarılır.
- **v1 mesajı açarken:** gönderenin anahtarı (`k`; kendi diğer cihazımdan gelende alıcının
  `r`'si) o kişi için kabul edilmiş anahtarlardan biri değilse mesaj "[gönderenin anahtarı
  doğrulanamadı]" önekiyle gösterilir (sunucu herkesin açık anahtarıyla bir anahtar
  hesaplayabilir). "Benden" görünen bir v1 mesajında `k` benim anahtarım değilse açılmaz.
  Özel konuşmada iki kişiden başkasından gelen satır açılmaz.
- **Açılan mesajların deposu** her kaydı gönderene (`f`), konuşmanın diğer kişisine (`p`)
  ve v2'de gönderen cihaza (`d`) bağlar; aynı mesaj kimliği başka bir konuşmada ya da başka
  bir gönderenle gelirse depodan açılmaz. 4.1 öncesi kayıtlar ilk kullanımda bağlanır.
  Geçmiş yedeğindeki `p`/`f` geri yüklemede korunur.
- **Oturum onarımı** yalnızca bu cihazın gönderdiği (`f` = ben, `d` = bu cihaz) ve isteğin
  adını verdiği konuşmadaki (`p`) bir mesaj için, o konuşmanın diğer kişisine ya da bana
  cevaplanır; gövde depodaki `p` ile mühürlenir.
- **Yakındakiler** özel mesajları üye listesindeki anahtarı aynı kurallardan geçirir:
  sabitlenmiş ya da imzalı anahtarla çelişen liste anahtarı kullanılmaz.
- **Şifreli ekler:** çözülmüş dosyaların bellek önbelleği ek kimliği ile birlikte dosya
  anahtarına bağlıdır; diske açılan dosyalar her çalıştırmada yeni, yalnızca kullanıcının
  açabildiği (0700) bir klasöre yazılır; indirme mesajdaki boyutla (en çok 1 GiB) ve süreyle
  sınırlıdır.

**Uyumluluk:** 4.0 sunucuları `ksig` tutmaz ve vermez; 4.1 uygulamaları o zaman yalnızca
sabitlemeyle korunur (ilk görüşte güven). 4.0 ve öncesi uygulamalar `ksig`'i yok sayar,
eskisi gibi çalışır; onlarla v1 sürer, 4.1 uygulaması bunu bir kez uyarır.

### Şifreli geçmiş yedeği

- Her cihaz, açtığı ve gönderdiği **v2** mesajları (`{id, h, p: kişi, f: gönderen, ts, t,
  a?, vo?}`; eklerin anahtarları dahil) sırada toplar; 40 mesaj ya da 15 saniyede bir,
  ~30 000 karakterlik parçalar halinde gönderir (`e2ee.history.put`). Parça:
  `base64(nonce ‖ AES-256-GCM(geçmiş anahtarı, JSON))`, ek doğrulanmış veri
  `"magnup-history-v2|parça kimliği"`. v1 mesajlar yedeklenmez (her zaman açılırlar).
- Geçmiş anahtarı tohumdan türetilir; tohum yalnızca kurtarma şifresiyle (Argon2id
  19 MiB, 2 tur) açılır. Anahtarın doğrudan şifreden değil tohumdan türetilmesi, cihazın
  şifreyi saklamadan yedek yazabilmesi ve şifre değiştirilince yedeğin yeniden şifrelenmek
  zorunda kalmaması içindir (karardan sapma; güvenlik zinciri aynı: şifre → tohum →
  anahtar).
- Yeni cihaz kilidi açınca tüm parçaları indirir, açar, kendi deposuna koyar.
- **Sınırlar:** parça en çok 48 000 karakter; kişi başına en çok 2000 parça ve 32 MiB.
  Dolunca en eski parçalar silinir. Bir mesajı birden çok cihaz yedekleyebilir; geri
  yüklerken birleşir.

### Güvenlik numarası

Signal'in sayısal parmak izi: her taraf için `SHA-512(0x0000 ‖ anahtar ‖ kullanıcı adı)`,
sonra 5200 kez `SHA-512(önceki ‖ anahtar)`; ilk 30 bayt 5'erlik 6 parçaya bölünür, her biri
`mod 100000` ile 5 hane. İki tarafın 30 hanesi küçükten büyüğe yan yana: 60 hane.
Anahtar, hesap imza anahtarıdır (ham 32 bayt); kullanıcı adı küçük harfle. QR kod iki
adı ve iki anahtarı taşır (`magnup-guvenlik:1:ben:anahtar:o:anahtar`). 2.0'dan beri
Android'de kamerayla okunur (`mobile_scanner`): okunan kodda önce karşı tarafın adı ve
anahtarı, sonra benimki olmalı (`E2ee.checkSafetyCode`); dördü de tutarsa doğrulanır.
Elle karşılaştırma her platformda durur.

### Oturum onarımı (2.0)

Cihaz kendisine zarf olan bir v2 mesajı açamazsa `e2ee.repair {id, device}` ister; sunucu
yalnızca gönderene iletir. Gönderen cihaz (zarfın `d`'si) mesajın içeriğini kendi deposundan
alır, istek sahibinin cihazını hesap imzasıyla doğrular, yeni bir tek kullanımlık ön
anahtarla **yeni X3DH oturumu** kurar, gövdeyi yeni bir içerik anahtarıyla ve aynı ek
doğrulanmış veriyle (`magnup-dm-v2|gönderen cihaz|gönderen|alıcı`) yeniden mühürler ve tek
zarfla `e2ee.resend` gönderir. Sunucu bunu `extra.e2ee.r[cihaz]` içinde tutar; alıcı önce
asıl zarfı, sonra `r`'yi dener. Yeni şifreleme ilkeli yok: aynı X3DH, Double Ratchet ve
AES-GCM. Sınırlar (mesaj başına 3 istek, 10 dakika arayla; cevap mesaj+cihaz başına bir
kez; sunucuda da hız sınırları) ve gerekçe: [GUVENLIK.md §4](GUVENLIK.md). Sonradan
eklenen cihaz için (zarfı olmayan mesaj) onarım yok; o eski mesajları yedekten alır.

### Süreli mesajlar (2.0)

Şifreli bir mesajın bitişi (`expires`) sunucudadır; cihaz açtığı mesajı depoya bitişiyle
(`x`) koyar, süre dolunca siler. Süreli mesajlar şifreli geçmiş yedeğinde **ayrı
parçalardadır**; parça `e2ee.history.put {id, data, expires}` ile bildirilen anda sunucuda
silinir, geri yüklemede süresi geçmiş kayıtlar atlanır.

### Karar 0047 §7'den farklar ve ayrıntılar

- **Kimlik anahtarı:** X25519 + Ed25519 (iki anahtar), XEdDSA değil (pakette yok).
- **Hesap imza anahtarı eklendi:** cihazları hesap imzalar; güvenlik numarası cihaz başına
  değil hesap başına (yeni cihaz numarayı değiştirmez, sunucu sahte cihaz ekleyemez).
- **Gövde bir kez, içerik anahtarı cihaz başına** şifrelenir (yukarıda, "Mesaj").
- **Geçmiş anahtarı tohumdan** türetilir; tohumu kurtarma şifresi açar (yukarıda).
- **Ekler ilk aşamada da şifreli** (`a` alanı); kararda yalnızca "iki taraf da şifreliyse"
  deniyordu, eski sürüm bir cihaz olsa da dosyalar şifresiz gitmez.
- **Önizleme** JPEG değil, 32 px'lik BMP: Flutter'da JPEG kodlayıcı yok, yeni bir bağımlılık
  eklenmedi.
- **QR okuyucu** 1.6'da yoktu; 2.0'da Android'e eklendi (karar 0048 §G).
- **Güvenlik numarası test vektörü:** libsignal'in kendi vektörü bu turda doğrulanamadı;
  algoritma bağımsız bir Python uygulamasıyla karşılaştırılarak test edildi. X25519,
  Ed25519 ve HKDF için RFC 7748, RFC 8032 ve RFC 5869 vektörleri testte.

### Bilinen sınırlar

- **Yedek, ileri gizliliği kısmen geri alır:** hesap tohumunu (bir cihazdan) ve sunucudaki
  yedeği birlikte ele geçiren biri yedekteki geçmişi okuyabilir. İstemeyen yedeği kapatır.
  Tohum, kilitli kopyası sunucuda olduğu için kurtarma şifresinin gücüne de bağlıdır
  (Argon2id yavaşlatır, engellemez).
- **Cihazdaki depo:** açılan mesajlar cihazda (şifreli) durur; cihazı ve anahtarlığını ele
  geçiren onları okur. Anahtarlık olmayan yerlerde (Secret Service'siz Linux) depo anahtarı
  uygulama klasöründedir.
- **Başlıklar şifreli değil:** ratchet başlığı (açık anahtar, numaralar) ve kimin hangi
  cihaza zarf gönderdiği sunucuda görünür (Signal'in "başlık şifreleme" ve "gizli gönderen"
  eklentileri yok).
- **Oturum onarımı** (2.0) yalnızca gönderen cihaz mesajı hâlâ deposunda tutuyorsa ve
  çevrimiçi olduğunda işe yarar. Bir cihaz durumunu tamamen kaybederse (uygulama verisi
  silinirse) yeni bir cihaz olarak kaydolur; eski mesajlar yedekten gelir.
- **Kanallar** uçtan uca şifreli değildir.
- Güvenlik numarası karşılaştırılmadıkça hesap imza anahtarını sunucu dağıtır (ilk
  görüşte güven). Doğrulanmış biri için değişiklik uyarıyla gösterilir.
- **İmzasız ilk aşama anahtarı** (karşı taraf 4.1'den önceki bir uygulamayla kurduysa ya
  da sunucu imzayı vermiyorsa) ilk görüşte güvenle sabitlenir; ilk görüşten önce sunucunun
  verdiği sahte bir anahtarı güvenlik numarası yakalamaz. İmza bir kez görüldükten sonra
  bu açık kapanır.

## Protokol

| Yöntem | Parametreler | Döner |
|---|---|---|
| `e2ee.setup` | `key`, `backup` (JSON metni, ≤ 4 KiB), `sign?` (Ed25519, 1.6), `ksig?` (4.1), `replace?`, `password?` (4.1) | `{}`. Başka bir anahtar ya da imza anahtarı varken `replace` olmadan `conflict`. Değişince hesabın tüm cihazları silinir. 4.1'den beri değiştirmek hesap parolasını da ister (`password_required`, yanlışsa `unauthorized`). |
| `e2ee.backup` | `v?: 2` | `{key, backup}`; `v: 2` ile ayrıca `sign, ksig, legacy, device?, otks?` |
| `e2ee.keys` | `users: [ad]` | `{keys: {ad: anahtar/null}, sign: {ad: anahtar/null}, ksig: {ad: imza/null}}` |
| `e2ee.device.publish` | `id, ik, sk, cert, spk: {id, pub, sig}, otks?: [{id, pub}]` (≤ 100) | `{otks: sayı}` |
| `e2ee.device.remove` | `id` | `{}` |
| `e2ee.devices` | `users: [ad]` (≤ 20) | `{users: {ad: {sign, ksig, legacy, devices: [...]}/null}}` |
| `e2ee.claim` | `devices: [id]` (≤ 20) | `{otks: {id: {id, pub}/null}}` |
| `e2ee.history.put` | `id, data` (≤ 48 000), `expires?` (2.0, ms) | `{}` |
| `e2ee.history.list` | — | `{chunks: [{id, size, created}]}` |
| `e2ee.history.get` | `ids` (≤ 40) | `{chunks: [{id, data}]}` |
| `e2ee.history.clear` | — | `{}` |
| `msg.send` | `e2ee: {v: 1, …}` ya da `{v: 2, …}` (yalnız özel mesajda; `text` yok sayılır) | olağan |
| `msg.edit` | `id, e2ee` (şifreli mesaj düz metinle düzenlenemez) | olağan; `message.edited` olayında `extra` |
| `e2ee.repair` (2.0) | `id, device` | `{}`; gönderene `e2ee.repair {id, target, device, user, sender}` |
| `e2ee.resend` (2.0) | `id, device, e2ee` (tek zarflı v2) | `{}`; cihaz sahibine `e2ee.resent {id, target, device, e2ee}` |

Olaylar: `e2ee.key {user, key, sign, ksig}` (uygulama anahtarı olaydan almaz, yeniden sorar), `e2ee.devices {user}` (bir kullanıcının cihazları
değişti), `e2ee.otks {device}` (yalnızca sahibine: tek kullanımlık ön anahtarlar azaldı).

v2 mesajda sunucu yalnızca biçimi ve şunu denetler: `d` gönderenin cihazıdır, zarflar
yalnızca iki kişinin cihazlarınadır. Şifreli mesajlar iletilemez (`forward` →
`bad_request`). Şema 23 (2.0): `e2ee_history.expires`, `messages.expires`. Veritabanı şeması 18: `users.e2ee_sign`, `sessions.e2ee_v`,
`e2ee_devices`, `e2ee_otks`, `e2ee_history` (şema 13: `users.e2ee_key`, `users.e2ee_backup`).
