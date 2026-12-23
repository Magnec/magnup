# Yakındakiler ve Güvendeyim

Sürüm: 3.1.0 (hazırlanıyor) · Karar: [0051 §A](kararlar/0051-surum-3-1-kapsami.md) ·
Protokol: [PROTOCOL.md §32](../protokol/PROTOCOL.md) · Şifreleme: [SIFRELEME.md](SIFRELEME.md) ·
Panel: [PANEL.md](PANEL.md#güvendeyim-guvendeyim-31)

**Yakındakiler**, internet (ya da sunucu) yokken aynı Magnup sunucusunun üyelerinin yakındaki
telefonlarla mesajlaşmasını sağlar: aynı Wi-Fi ağı, Bluetooth ve Wi-Fi Direct üzerinden; mesajlar
telefondan telefona **elden ele** taşınır ve internete ilk ulaşan telefon onları sunucuya teslim
eder. **Güvendeyim**, bir afette yöneticilerin herkese "Güvende misin?" diye sorduğu yoklamadır;
yanıtlar internetle ya da Yakındakiler üzerinden gelir.

1. [Kullanıcı için](#1-kullanıcı-için)
2. [Güvendeyim](#2-güvendeyim)
3. [Nasıl çalışır (teknik)](#3-nasıl-çalışır-teknik)
4. [Tehdit modeli](#4-tehdit-modeli)
5. [Sınırlar ve platformlar](#5-sınırlar-ve-platformlar)
6. [Cihazda doğrulanmayanlar](#6-cihazda-doğrulanmayanlar)

---

## 1. Kullanıcı için

- **Nereden açılır:** sunucu menüsü (sol üstte sunucunun adı) → **Yakındakiler**. Sunucuya
  30 saniyedir ulaşılamıyorsa sohbetin üstünde bir bant çıkar: "İnternet yok. Yakındakiler ile
  yakındaki kişilerle konuşabilirsin." → **Yakındakiler'i aç**.
- **Önce bir kez internet:** Yakındakiler, sunucuya internetle bağlıyken hazırlanır: uygulama
  sunucudan bu telefon için bir **kimlik** (sunucunun imzaladığı sertifika, 30 gün geçerli; her
  bağlanışta yenilenir) ve **üye listesini** (adlar, şifreleme anahtarları) alıp saklar. Hiç
  bağlanılmamış bir sunucu için Yakındakiler çalışmaz; ekranda bu söylenir.
- **Açma/kapama:** ekranın üstündeki anahtar. **Varsayılan kapalıdır**; açıkken telefon
  yakındakileri arar ve pil kullanır. Ekran açıkken sık (5 sn), arka planda seyrek (30 sn; Bluetooth
  dakikada 10 sn) arar. Android'de açıkken "Yakındakiler açık" kalıcı bildirimi durur (arka planda
  da çalışsın diye).
- **Oda:** yazılanlar yakındaki herkese ve onların yanındakilere ulaşır. Biri internete bağlanınca
  sunucudaki **#yakındakiler** kanalına düşer (yalnızca sunucu yazar; herkes okur, tepki verir).
  Bu kanaldaki mesajlarda ve özel mesajlarda "📡 internetsiz iletildi" işareti, üstüne gelince kaç
  telefonun taşıdığı görünür; saat, mesajın **yazıldığı** saattir.
- **Kişiler:** şu an yakında olanlar; yanlarında hangi yoldan ulaşıldığı (Wi-Fi, Bluetooth, Wi-Fi
  Direct simgesi) ve Bluetooth'ta sinyal ("çok yakın", "yakın", "uzakta"). Dokununca özel konuşma.
- **Özel mesaj:** her zaman **uçtan uca şifreli**: onları taşıyan telefonlar okuyamaz. Bunun için
  iki tarafın da şifrelemeyi açmış olması gerekir (Ayarlar → Gizlilik ve veriler); açık değilse
  ekran bunu söyler, odaya yazılabilir. Kişi yakında değilse mesaj elden ele gider; internete
  ulaşınca sunucudaki özel konuşmanıza normal şifreli mesaj olarak düşer.
- **Güvendeyim düğmeleri:** ekranın üstünde iki büyük düğme: **Güvendeyim** ve **Yardım lazım**.
  İsteğe bağlı kısa not (140 karakter) ve Android'de isteğe bağlı konum (bölüm 2).
- **Ayarlar** (sağ üstte): yollar tek tek açılıp kapanır (Aynı Wi-Fi ağı; Android'de Bluetooth ve
  Wi-Fi Direct); telefonda kaç mesaj ve ne kadar yer tutulduğu; **Taşınan mesajları sil**
  (başkalarından gelip senin taşıdıkların; kendi mesajların kalır).
- **İzinler (Android):** Bluetooth için "Yakındaki cihazlar" (Android 12+), Wi-Fi Direct için
  "Yakındaki Wi-Fi cihazları" (Android 13+); daha eski sürümlerde ikisi için de konum izni
  (Android'in kuralı; Magnup konumu bu izinle kimseye göndermez). Eksikse ekranda **İzin ver**
  düğmesi çıkar.
- **Web uygulaması:** tarayıcılar Wi-Fi, Bluetooth ve yerel ağa doğrudan erişime izin vermediği için
  Yakındakiler web'de çalışmaz; menüden açılınca bunu anlatan bir pencere çıkar. Güvendeyim
  yoklaması web'de de çalışır (internetle).

## 2. Güvendeyim

- **Kim başlatır:** sunucu sahibi ve **Yönetici** (`ADMIN`) izni olanlar; uygulamada sunucu menüsü →
  **Güvendeyim**, panelde **Güvendeyim** sayfası. Başlık (ör. "Deprem: güvende misiniz?"), isteğe
  bağlı not (toplanma yeri, bölge) ve süre (1 saat … 7 gün ya da elle bitirilene kadar). Aynı anda
  tek yoklama sürer.
  - *Neden yeni bir izin değil:* izin bitleri 32'yi aştığında web uygulaması ve panel (JavaScript'te
    bit işlemleri 32 bitlik) yanlış hesaplar; toplu silme izni son boş biti (31) kullandı. Yoklama
    nadir ve herkesi ilgilendiren bir iş olduğu için yöneticilere bırakıldı. İzin modeli 64 bite
    güvenle taşındığında ayrı bir izin olabilir.
- **Üyeler:** sohbetin üstünde kırmızı bant: başlık + **Güvendeyim** / **Yardım lazım** / Ayrıntı.
  Yanıt sonradan değiştirilebilir (en yenisi geçerli). Yanıt verince bant kalkar.
- **Görünürlük:** yoklama, sayılar (güvende / yardım lazım / yanıtlamadı), herkesin yanıtı ve notu
  tüm üyelere açıktır; yanıtlamayanların adları da (en çok 300 ad; sayı her zaman tam). **Konum**
  yalnızca yanıtlayan kişiye, yoklamayı başlatana ve yöneticilere görünür.
- **Konum:** yalnızca kişi işaretlerse; varsayılan **yaklaşık** (enlem/boylam iki ondalığa
  yuvarlanır, ~1 km; doğruluk en az 1000 m yazılır). "Tam konum gönder" seçilirse beş ondalık.
  Android'in son bilinen konumu kullanılır (GPS açmaya zorlamaz); konum alınamazsa söylenir,
  konumsuz gönderilebilir. Linux'ta konum yok.
- **İnternet yokken:** Yakındakiler ekranındaki düğmeler aynı yanıtı imzalı bir öğe olarak
  yakındakilere gönderir; internete ulaşan bir telefon onu sunucuya teslim eder. Sunucu yanıtı,
  öğenin yazıldığı anda süren yoklamaya sayar (öğe yoklamanın kimliğini biliyorsa onu, bilmiyorsa o
  sırada süreni; yoklama yoksa yalnızca kanala satır düşer). Yanıtın yanında "Yakındakiler ile
  geldi" ve aktarma sayısı görünür. Aynı kişinin iki yanıtından **yazılış saati yeni olan** kalır.
- **Bitiş:** elle (başlatan ya da bir yönetici) veya süre dolunca kendiliğinden (sunucu her okumada
  saate bakar; ayrı bir zamanlayıcı yok). Bittikten sonra yanıt verilemez; internetsiz verilmiş ve
  sonradan gelen yanıtlar, yoklama sürerken yazıldılarsa yine sayılır.
- **Panel:** canlı sayılar, yanıt tablosu (önce "yardım lazım"), konum için OpenStreetMap bağlantısı,
  yanıtlamayanlar, eski yoklamalar; sayfa açıkken 10 saniyede bir yenilenir. Denetim kaydında
  `safety.start` / `safety.end`.

## 3. Nasıl çalışır (teknik)

### Parçalar

| Parça | Nerede | Ne yapar |
|---|---|---|
| İmza ve biçim | `crates/magnup-proto/src/nearby.rs` | Sertifika ve öğe biçimi, imzalanan baytlar, denetim (sunucu ve istemci aynı kodu kullanır) |
| Çekirdek | `crates/magnup-core/src/nearby/` | Depo (SQLite, sınırlı), eşitleme konuşması, aynı ağda UDP keşif + TCP, Android bağlantıları için köprü |
| FFI | `crates/magnup-ffi` | `{cmd: "nearby", op, p}`; olaylar `source: "Nearby"` |
| Uygulama | `app/lib/core/nearby.dart`, `app/lib/ui/nearby_ui.dart` | Anahtar, sertifika, üye listesi, şifreli özel mesaj, sunucuya teslim, Güvendeyim, ekranlar |
| Android | `app/android/.../NearbyTransport.kt` | Bluetooth LE + L2CAP, Wi-Fi Direct, çoklu yayın kilidi, konum |
| Sunucu | `crates/magnupd/src/api_nearby.rs`, `api_safety.rs` | Sertifika, üye listesi, teslim alma; Güvendeyim |

### Kimlik ve güven

- **Sunucu anahtarı:** her sunucunun bir Ed25519 anahtarı vardır (ilk kullanımda üretilir,
  veritabanında `nearby_server`; yedekle birlikte taşınır). Açık yarısı **sunucu kimliğidir**
  (`srv`, base64url).
- **Cihaz anahtarı:** telefon, uçtan uca şifreleme açıksa ve bu cihazın şifreleme kimliği varsa
  **cihazın şifreleme imza anahtarını** (Ed25519, [SIFRELEME.md](SIFRELEME.md) "Cihaz kimliği")
  kullanır; sunucu bunun gerçekten o cihazın yayımlanmış anahtarı olduğunu denetler ve sertifikaya
  cihaz kimliğini yazar. Şifreleme kapalıysa telefon Yakındakiler için ayrı bir Ed25519 anahtarı
  üretir ve anahtarlıkta tutar (`nearby` gizi). Böylece şifrelemesi kapalı kişiler de odaya yazabilir
  ve Güvendeyim yanıtı verebilir.
- **Sertifika:** internet varken `nearby.cert {key, e2ee?}`: sunucu (sunucu, kullanıcı kimliği,
  kullanıcı adı, cihaz anahtarı, bitiş) üzerine kendi anahtarıyla imza atar; 30 gün geçerli,
  uygulama 25 günden az kalınca yeniler.
- **Öğe imzası:** her öğe cihaz anahtarıyla imzalanır. Bir telefon, sunucu kimliğini bir kez
  görmüşse (kendi sertifikasından) başka birinin öğesini internetsiz denetleyebilir: sertifikadaki
  sunucu imzası + öğedeki cihaz imzası. Üye listesini o kişi listeye girdikten sonra hiç görmemiş
  olsa bile çalışır (sertifika yeter).
- **Kimler kabul edilir:** yalnızca ortak bir sunucusu olanlar. Tanımadığı sunucunun sertifikası,
  imzasız ya da imzası tutmayan öğe sessizce atılır; ortak sunucusu olmayan cihazla bağlantı
  kapatılır.
- **Bağlantıda kimlik kanıtı:** sertifikalar herkese açıktır (her öğede taşınır); bu yüzden bir
  sertifikayı göstermek bir şey kanıtlamaz. Her bağlantıda iki taraf rastgele birer sayı (nonce)
  gönderir ve sertifikadaki cihaz anahtarıyla iki sayıyı ve iki düğüm kimliğini imzalar
  (aşağıda "Eşitleme konuşması"). Yalnızca imzası tutan hesaplar "Kişiler" listesine girer ve
  bağlantıya düğüm kimliğini verir.

### Öğe

```json
{"id": "<16 rastgele bayt, base64url>", "cert": {"srv", "uid", "name", "key", "e2ee"?, "exp", "sig"},
 "ts": 1766300000000, "ttl": 259200, "kind": "room | dm | safe", "to": 7,
 "body": "<JSON metni>", "sig": "<cihaz imzası>", "hops": 2}
```

- İmzalanan baytlar satır satır düz metin (JSON düzenlemesine bağlı değil):
  `magnup-nearby-item-v1\n{id}\n{srv}\n{uid}\n{key}\n{ts}\n{ttl}\n{kind}\n{to}\n{body}`;
  sertifika: `magnup-nearby-cert-v1\n{srv}\n{uid}\n{name}\n{key}\n{e2ee}\n{exp}`.
- `hops` imzasızdır: her alan telefon bir artırır (en çok 16). Bir taşıyıcı onu değiştirebilir;
  yalnızca bilgi amaçlıdır.
- Gövdeler: oda `{"t": metin}` (en çok 1000 karakter); özel `{"e2ee": {v: 1, n, c, k, r}}`;
  Güvendeyim `{"s": "ok"|"help", "note"?, "loc"?: {lat, lon, acc}, "poll"?}`. Gövde en çok 4 KiB.

### Özel mesajların şifrelenmesi

Özel mesaj, uçtan uca şifrelemenin **ilk aşama (v1)** biçimidir: `AES-256-GCM(HKDF(X25519(benim
hesap anahtarım, onun hesap anahtarı)))`, ek doğrulanmış veri `magnup-dm-v1|k|r`. İkinci aşama
(Double Ratchet) internetsiz kullanılamaz: karşı tarafın tek kullanımlık ön anahtarını sunucudan
almak gerekir. Karşı tarafın açık anahtarı, internet varken saklanan üye listesinden gelir; 4.1'den beri
listede hesap imza anahtarı (`sign`) ve onun anahtar üzerindeki imzası (`ksig`) da vardır.
Uygulama liste anahtarını çevrimiçi şifrelemedeki kurallardan geçirir: imzalıysa doğrular,
o kişi için daha önce sabitlenmiş bir anahtarla çelişirse kullanmaz
([SIFRELEME.md](SIFRELEME.md) "İlk aşama anahtarının imzası"). Açarken de gönderenin anahtarı
o kişi için kabul edilmiş değilse mesaj uyarı önekiyle gösterilir.
Sunucu teslim alınca mesajı olduğu gibi özel konuşmaya koyar (`k` ve `r`, iki kişinin sunucudaki
anahtarlarıyla aynı olmalı); uygulamalar onu sıradan bir v1 şifreli mesaj olarak açar. Bedeli:
**ileri gizlilik yok** (hesap anahtarı ele geçerse bu mesajlar da açılır) ve özel mesajın kime
gittiği (`to`) taşıyıcılara görünür.

**Oda mesajları ve Güvendeyim yanıtları şifresizdir**, yalnızca imzalıdır: herkese gitmeleri
amaçlanmıştır; taşıyan telefonlar (yalnızca aynı sunucunun üyeleri) okuyabilir.

### Elden ele (store-and-forward)

| Değer | |
|---|---|
| Ömür | Varsayılan ve en çok **72 saat** (`ttl`, en az 60 sn) |
| Aktarma | En çok **16** |
| Telefondaki depo | En çok **5000** öğe ve **16 MiB**; kişi başına en çok **300** öğe |
| Silinme sırası | Süresi dolan → sunucuya ulaşmış olanlar → başkalarının en eskileri; kendi öğelerin yalnızca süresi dolunca |
| Saat kayması | Göndericinin saati 1 saate kadar ileride olabilir |
| Bir bağlantıdan | 10 dakikada en çok 3000 öğe; çerçeve en çok 512 KiB |
| Aynı ağda gelen bağlantılar (4.1) | El sıkışmayı bitirmemiş en çok 16, aynı adresten en çok 2; fazlası hemen kapatılır |
| İşaretle arama (4.1) | Yalnızca 47475 ya da geçici port (≥ 32768); aynı anda en çok 8, dakikada en çok 20, adres başına bir |

Depo çekirdekte SQLite (`nearby.db`, uygulama klasöründe). "Tüm verileri sil" onu da siler.

### Eşitleme konuşması

Her bağlantıda (hangi yoldan olursa olsun) çerçeveler `4 bayt uzunluk + JSON`:

1. İki taraf `hello {v: 2, node, nonce, tags}` gönderir: rastgele düğüm kimliği, bu bağlantı
   için yeni bir rastgele sayı (16 bayt) ve sunucularının **günlük etiketleri** (aşağıda). Ad
   ya da sertifika yok. Etiketlerden hiçbiri bizim bir sunucumuza uymuyorsa `bye`.
2. `proof {p}`: etiketi uyan her sunucu için HMAC-SHA-256(anahtar = sunucu kimliğinin tamamı,
   `magnup-nearby-member-v1\n{gönderen düğüm}\n{alan düğüm}\n{alanın nonce'u}`). Bunu
   yalnızca sunucu kimliğinin tamamını bilen (sertifikasında görmüş, yani üye olan) yapabilir.
   Geçerli kanıt yoksa `bye`.
3. Ancak bundan sonra `auth {certs, sigs}`: **yalnızca kanıtlanan sunucuların** sertifikaları
   ve her biri için cihaz anahtarının imzası:
   `magnup-nearby-hello-v1\n{srv}\n{imzalayan düğüm}\n{öteki düğüm}\n{imzalayanın nonce'u}\n{ötekinin nonce'u}`.
   İmzası tutmayan sertifika yok sayılır; hiçbiri tutmazsa `bye`. Başka bir bağlantıdan
   kopyalanan imza işe yaramaz (nonce'lar her bağlantıda yeni).
4. Her ortak sunucu için `inv {srv, sum, n}`: elindeki canlı öğe kimliklerinin SHA-256 özeti (ilk 16
   bayt). Özetler aynıysa iş biter.
5. Farklıysa `ids {srv, ids}` (en çok 5000 kimlik); karşı taraf eksikleri `items {list}` ile, 50'şer
   gönderir.
6. Bağlantı açık kaldıkça yeni öğeler hemen gider (karşı tarafın bildiği kimlikler hatırlanır, aynı
   öğe ikinci kez gitmez). 30 sn'de bir `ping`; 90 sn ses gelmezse bağlantı kapanır.

Aynı cihaza iki bağlantı olursa (iki yol birden ya da iki taraf aynı anda aradıysa) iki uç da
**aynı bağlantıyı** tutar: iki nonce'tan (sıralanıp) çıkan özet küçük olan kalır; saat
karşılaştırılmaz, iki taraf aynı sonuca varır. "Aynı cihaz", aynı düğüm kimliği **ve** iki
bağlantıda da imza atmış ortak bir hesap anahtarı demektir: başkasının düğüm kimliğini (işarette
açıkça görünür) kullanan biri gerçek bağlantıyı düşüremez.

Sürüm 1 konuşması (sertifikalar ilk çerçevede) 3.1 öncesi test sürümlerindeydi; kabul edilmez.

**Günlük etiket:** HMAC-SHA-256(anahtar = sunucu kimliği, `magnup-nearby-tag-v1\n{UTC gün
numarası}`) sonucunun ilk 8 harfi. Dün, bugün ve yarının etiketi kabul edilir (saati kaymış
telefonlar). Sunucu kimliğinin tamamını bilmeyen, etiketten sunucuyu çıkaramaz ve etiket
üretemez; etiket her gün değişir.

### Yollar

- **Aynı Wi-Fi ağı (Linux ve Android, çekirdekte):** UDP **47474**'e yayın (255.255.255.255) ve
  çoklu yayın (239.255.42.99) "işaret" paketleri: `{"magnup-nearby": 2, node, port, tags:
  [sunucuların günlük etiketleri]}`. Ortak sunucusu olan bir işaret duyulunca TCP (**47475**, doluysa
  rastgele bir port; işaret hangisi olduğunu söyler) ile bağlanılır: düğüm kimliği küçük olan arar,
  12 sn'de bağlantı olmazsa öteki de arar. mDNS/NSD kütüphanesi kullanılmadı: düz UDP Linux ve
  Android'de aynı çalışır, yeni bağımlılık gerekmez. Android'de Yakındakiler açıkken çoklu yayın
  kilidi tutulur. İstemciler birbirini göremeyen ağlarda ("istemci yalıtımı", birçok halka açık
  Wi-Fi) bu yol çalışmaz.
- **Bluetooth (Android 10+):** her telefon Bluetooth LE ile Magnup hizmetini (UUID
  `6d61676e-7570-4e65-6172-627930303031`) duyurur; hizmet verisinde L2CAP kanalının numarası (PSM)
  ve rastgele 4 baytlık bir belirteç vardır (31 baytlık reklama sığsın diye adsız). Birbirini gören
  telefonlar **şifresiz (insecure) L2CAP bağlantı kanalı** açar: eşleştirme gerekmez, kimlik ve
  bütünlüğü Magnup imzaları sağlar. GATT yerine L2CAP seçildi: akış gibi çalışır, parçalama ve MTU
  derdi yok, aynı çerçeveleme kullanılır. Baytlar Dart üzerinden çekirdeğe geçer. Belirteci küçük
  olan arar; 12 sn sonra öteki de. Tarama ekran açıkken sürekli (düşük gecikme), arka planda
  dakikada 10 sn (düşük güç). Android bir uygulamaya 30 saniyede 5'ten fazla tarama başlatmayı
  yasaklar: ekran açılıp kapanınca radyo ancak 1,5 sn durulduktan sonra (ve yalnızca gerçekten
  değiştiyse) yeniden başlar, aynı anda tek tarama döngüsü olur, 30 sn'de 4 başlatmaya
  yaklaşınca bir sonraki başlatma ertelenir.
- **Wi-Fi Direct (Android):** `_magnup._tcp` DNS-SD hizmeti duyurulur ve aranır (TXT kaydında
  belirteç); belirteci küçük olan ötekini gruba davet eder. Android karşı tarafa bir **davet
  onayı** gösterebilir (sürüme ve üreticiye göre). Grup kurulunca grup sahibi olmayan telefon,
  çekirdeğe grup sahibinin adresini verir; çekirdek TCP 47475'e bağlanır ve konuşma aynı Wi-Fi'deki
  gibi sürer. Arama ekran açıkken 20 sn'de, arka planda 2 dakikada bir.

Google'ın Nearby Connections kütüphanesi kullanılmaz (karar 0049, F-Droid); hepsi Android'in kendi
API'leri.

### Sunucuya teslim

İnternet gelince uygulama (her sunucu için, 100'erli) çekirdekten o sunucunun teslim edilmemiş
öğelerini alır ve `nearby.upload {items}` çağırır. Sunucunun `error` verdiği öğeler bir kenara
konur: 1 dakika sonra, her denemede iki katı bekleyerek (en çok 6 saat) yeniden denenir; 8
denemeden sonra bırakılır (telefonda kalır, yakındakilere taşınmaya devam eder; bir başkası
teslim edebilir). Böylece takılan bir öğe yenilerin önünü kesmez. Bekleyen ve bırakılan öğe
sayısı Yakındakiler ekranının üstünde yazar. **Herhangi bir üye** başkasının öğesini teslim
edebilir (asıl amaç budur). Sunucu her öğeyi denetler: sunucu kimliği kendisi mi, sertifika imzası,
cihaz imzası, biçim, yaş (en çok 72 saat + 1 gün), yazan hâlâ üye mi (askıda değil). Sonra
**internetle gönderilen mesajın kuralları** (yazana, teslim edene değil): doğrulama düzeyi
(kurallar, yeni üye bekleme süresi; Güvendeyim yanıtları hariç), `#yakındakiler`'de susturma ve
yavaş mod (mesajların **yazıldığı** saatlere göre; kanalı ya da mesajları yönetenler hariç) ve
**yazar başına sınır**: bir öğenin 5 dakika öncesi ve sonrası içinde yazılmış en çok 30 oda
mesajı, 60 özel mesaj, 10 Güvendeyim satırı. Sınırı aşan ya da susturulmuş birinin Güvendeyim
yanıtı yoklamaya yine sayılır; yalnızca kanaldaki satırı yazılmaz. Kimliğiyle
bir kez saklar (`nearby_items`, 8 gün tutulur): aynı öğeyi ikinci getiren `dup` alır. Sonuç öğe
başına: `ok`, `dup` ya da ret nedeni (`signature`, `cert`, `server`, `expired`, `future`, `format`,
`keys`, `blocked`, `banned`, `user`, `verification`, `muted`, `slow`, `limit`). Uygulama `error`
dışındaki her sonucu "bitti" sayar (reddedilen bir öğeyi yeniden denemek işe yaramaz).

Teslim alınanlar: oda → `#yakındakiler` (ilk öğede kurulur; `@herkes` için yazma ve dizi kapalı;
yazar ve teslim eden üye yapılır); özel → iki kişinin özel konuşması (engellenmişse `blocked`);
Güvendeyim → yoklama + kanalda "✅ Güvendeyim: not" / "🆘 Yardım lazım: not" satırı. Mesajın
`extra.nearby = {id, hops, created, received}` alanı uygulamalarda işareti gösterir; `ts` yazıldığı
saattir.

Sertifika (`nearby.cert`) yalnızca doğrulanmış (`verified = 1`) ve askıda olmayan hesaplara
verilir.

Sınırlar: bir çağrıda en çok 100 öğe, kişi başına dakikada 30 çağrı, öğe başına veritabanı kilidi
kısa tutulur ([PERFORMANS.md](PERFORMANS.md) kuralları).

### Veritabanı (şema 30)

`nearby_server (seed)`, `nearby_items (id, from_id, kind, created, received, uploader, hops,
message_id)` (dizinler: `received`; yazar başına sınır için `(from_id, kind, created)`), `safety_polls (title, note, by_id, created, ends, ended)`, `safety_answers (poll_id,
user_id, status, note, lat, lon, acc, ts, via, hops)`.

## 4. Tehdit modeli

| Tehdit | Ne olur |
|---|---|
| Başka birinin adına yazmak | Olmaz: sertifikayı sunucu imzalar, öğeyi cihaz anahtarı. Ad değiştirmek sunucu imzasını bozar. |
| Başkasının sertifikasını yeniden göstermek (sahte "yakında") | Olmaz: bağlantıda her sertifika için cihaz anahtarıyla iki tarafın yeni nonce'ları imzalanır; anahtarı olmayan imzalayamaz, eski bir bağlantının imzası tutmaz. Yalnızca imzası tutan hesaplar Kişiler'e girer. |
| Başkasının düğüm kimliğini kullanıp gerçek bağlantıyı düşürtmek | Olmaz: iki bağlantı yalnızca aynı düğüm kimliği **ve** ikisinde de imza atmış ortak bir hesap anahtarı varsa "aynı cihaz" sayılır. Kalan küçük etki: aynı sunucunun bir üyesi başkasının düğüm kimliğiyle bağlanırsa, o cihazın işaretine karşı bizim aramamız atlanır (öteki taraf 12 sn sonra yine arar). |
| Ağdaki herkese adların sızması | Bağlanan herkes yalnızca rastgele düğüm kimliği, nonce ve günlük etiketleri görür. Adlar (sertifikalar), bağlanan cihaz bir sunucumuzun **tam kimliğini** bildiğini kanıtladıktan sonra ve yalnızca o sunucunun sertifikası gider. Tam kimliği bilenler: o sunucunun üyeleri, eski üyeler ve bir üyenin öğesini/sertifikasını görmüş herkes (sunucu kimliği gizli bir anahtar değildir). Daha güçlüsü (ör. önce karşı tarafın imzası) bir tarafın önce açılmasını gerektirir; bunun yerine iki taraf aynı anda kanıtlar. |
| İşaretlerden sunucuyu tanımak / izlemek | UDP işareti aynı Wi-Fi'deki **herkese** gider. 3.1'in ilk hâlinde sunucu kimliğinin ilk 8 harfini taşıyordu (aynı sunucunun üyeleri her yerde, her gün aynı değeri yayıyordu). Şimdi günlük etiket (sunucu kimliğiyle HMAC): dışarıdan biri etiketten sunucuyu bulamaz ve günler arasında eşleyemez. Ödünleşim: **aynı gün içinde** etiket sabittir; aynı sunucunun üyeleri aynı etiketi yayar ("bu iki telefon aynı topluluktan" anlaşılır) ve sunucunun tam kimliğini bilen biri etiketin hangi sunucu olduğunu hesaplayabilir. Düğüm kimliği uygulama açık kaldıkça aynıdır (her açılışta yenilenir). Etiketi her işarette değiştirmek (rastgele tuzla) dinleyicinin her işarette her sunucusu için ayrı hesap yapmasını gerektirirdi; pil ve işaret boyutu için seçilmedi. |
| Başka bir sunucunun üyesi / Magnup olmayan cihaz | Ortak sunucu yoksa bağlantı kapanır; öğeleri saklanmaz. |
| Yolda değiştirmek | İmza bozulur, öğe atılır. Yalnızca `hops` değiştirilebilir (bilgi amaçlı). |
| Eski öğeyi yeniden yaymak | Kimlik aynı olduğu için telefonlar ve sunucu bir kez saklar; ömür dolunca hiçbir yerde kabul edilmez. |
| Özel mesajı okumak | Taşıyıcılar okuyamaz (uçtan uca şifreli). Kime gittiğini ve ne zaman yazıldığını görürler. |
| Oda mesajını okumak | Aynı sunucunun yakındaki üyeleri okuyabilir (amaç bu). |
| Bir üyenin seli (spam) | Telefon başına kişi başı 300 öğe, bağlantı başına 10 dakikada 3000 öğe, gövde 4 KiB; sunucuda çağrı ve öğe sınırları. Teslimde yazara internetteki kurallar uygulanır: doğrulama düzeyi, `#yakındakiler`'de susturma ve yavaş mod, yazar başına sınır (`verification`, `muted`, `slow`, `limit`). Sunucuda askıya alınmış kişinin öğeleri reddedilir ve yeni sertifika alamaz, ama internetsiz telefonlar bunu bilemez (eski sertifika 30 güne kadar geçerli kalır). |
| Sunucunun kendisi | Sunucu kendi üyeleri için sertifika verir; kötü niyetli bir sunucu sahte bir "üye" sertifikası üretebilir (sunucuya zaten güvenilir). Cihaz anahtarı şifreleme anahtarıysa sertifikadaki cihaz kimliği, güvenlik numarasıyla doğrulanan hesap anahtarına bağlanabilir; uygulama bunu şimdilik ayrıca göstermiyor. |
| Konum | Yalnızca kişi işaretlerse, varsayılan ~1 km; sunucuda yalnızca yöneticiler ve başlatan görür. İnternetsiz gönderilen Güvendeyim yanıtındaki konum ise **şifresizdir**: taşıyan telefonlar görebilir (ekranda söylenir: "yaklaşık"). |
| Pil ve konum izni | Varsayılan kapalı; eski Android'lerde Bluetooth taraması konum izni ister (Android kuralı); Magnup bu izinle konum toplamaz. |

## 5. Sınırlar ve platformlar

| | Android | Linux | Web |
|---|---|---|---|
| Aynı Wi-Fi ağı | ✔ | ✔ | — |
| Bluetooth | Android 10+ (L2CAP) | — | — |
| Wi-Fi Direct | ✔ (davet onayı çıkabilir) | — | — |
| Arka planda | ✔ kalıcı bildirimle | uygulama açıkken | — |
| Güvendeyim konumu | ✔ (son bilinen konum) | — | — |
| Güvendeyim yoklaması (internetle) | ✔ | ✔ | ✔ |

- Erim: Bluetooth birkaç on metre (duvarlar azaltır), Wi-Fi Direct ~50–100 m. Mesajların uzağa
  gitmesi, insanların yer değiştirmesine bağlıdır (elden ele).
- Hız: küçük metin mesajları için tasarlandı; dosya, resim ve sesli mesaj yok.
- İnternetsiz özel mesaj ileri gizlilik taşımaz (yukarıda).
- Yakındakiler'de tepki, düzenleme ve silme yok. Sunucuya ulaşmış bir mesaj sunucuda silinebilir;
  telefonlarda ömrü dolana kadar durur.
- Sunucudaki üye listesi 6 saatte bir yenilenir; listede olmayan biri (ör. yeni üye) yine de
  sertifikasıyla tanınır, ama şifreli özel mesaj için anahtarı bilinmez.

## 6. Cihazda doğrulanmayanlar

Bu turda gerçek cihaz yoktu. Denetlenenler: Rust birim testleri (imza, depo sınırları, eşitleme,
iki süreç içi düğümle UDP keşif + TCP), sunucu testleri, Dart testleri, Android hata ayıklama
APK'sının derlenmesi (Kotlin derleniyor). **Gerçek telefonlarda denenmedi:** Bluetooth LE reklam ve
tarama, L2CAP bağlantıları, Wi-Fi Direct grubu ve davet onayı, Android'de çoklu yayın kilidiyle UDP
işaretleri, izin pencereleri, arka planda kalıcı bildirimle çalışma, konum. İlk sahada denemede
özellikle bakılacaklar: iki telefonun birbirini bulma süresi, ekran kapalıyken Bluetooth taramasının
Android tarafından kısılması, Wi-Fi Direct davetinin üreticiye göre davranışı.
