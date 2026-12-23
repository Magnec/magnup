# Görüşmeler 4.2: kalite, görüntü yönü, Android'de gelen arama, küçük pencere

Tarih: 2026-12-23 · Karar: [0061 §A](kararlar/0061-surum-4-2-0.md) · Protokol: PROTOCOL §10.4, §13 ·
Önceki: [GORUSMELER-4-0.md](GORUSMELER-4-0.md), [GORUSMELER-UYGULAMA-4-0.md](GORUSMELER-UYGULAMA-4-0.md) ·
Dal: `v42-voice`

Proje sahibinin bildirdikleri: ses gidip geliyor ya da robotik, görüşme kopuyor, gecikme veya yankı,
tek taraf duymuyor; telefondan kamera açılınca görüntü masaüstünde yan duruyor; Android'de arama
çalmıyor (arka planda, uygulama kapatılmışken, ekran kilitliyken **ve uygulama açıkken de**;
telefonda "Arka planda hep bağlı kal" açık). Seçimi: LiveKit gömülmez, kendi SFU'muz geliştirilir.

Bu belge her bulguyu, kanıtını, ölçümünü ve yapılan düzeltmeyi anlatır. Ölçümler bu makinede
(2 çekirdek, hata ayıklama derlemesi) `crates/magnupd/examples/voice_bench.rs` ve
`crates/magnupd/tests/voice.rs` ile alındı.

## 1. Görüntü yan duruyor

**Kök neden (sunucu).** Telefonun libwebrtc'si karşı taraf RTP `urn:3gpp:video-orientation`
(CVO) uzantısını kabul ettiğinde kareleri kendisi döndürmez, yalnızca "90° döndür" diye etiketler.
SFU (str0m) bu uzantıyı istemcinin teklifine verdiği cevapta kabul ediyordu (str0m'in varsayılan
uzantı listesinde 13 numarada), yani telefon döndürmeyi bıraktı; ama SFU kareyi izleyicilere
iletirken (`voice.rs` `forward`) bu değeri yazmıyordu. İzleyici etiketsiz, dönmemiş kare aldı: dik
tutulan telefonun görüntüsü yan.

**Kanıt.** Yeni test `a_phone_cameras_rotation_reaches_the_viewer`: gönderen her kameraya 90°
etiketi koyar, izleyici gelen karelerdeki etiketi sayar. Düzeltmeden önce **244 karenin 0'ında**
etiket vardı; sonra hepsinde. Test ayrıca sunucunun izleyiciye gönderdiği teklifte uzantının
bulunduğunu denetler.

**Düzeltme.** `forward` gelen karenin `ext_vals.video_orientation` değerini str0m'in yazıcısına
verir (`.video_orientation(o)`); str0m değeri karenin son paketinden okur, iletilen karenin her
paketine yazar.

**Uygulamalar dönmüş kareyi doğru gösteriyor mu?** İncelendi:

- Web: tarayıcı kendisi döndürür.
- Android: flutter_webrtc'nin `SurfaceTextureRenderer`'ı (libwebrtc `EglRenderer`) kareyi döndürerek
  çizer; Dart tarafına dönmemiş boyutu ve açıyı bildirir, `RTCVideoView` en-boy oranını açıya göre
  çevirir. Doğru.
- Masaüstü (Linux, Windows): flutter_webrtc'nin C++ çizicisi `ConvertToARGB`'yi çağırıyor; derlenmiş
  `libwebrtc.so` içinde bu işlevin önce `webrtc::I420Buffer::Rotate`, sonra kareyi dönmemiş boyuta
  `ScaleFrom` ile sığdırdığı görüldü (`objdump`, m150). `RTCVideoView` kutuyu döndürülmüş en-boy
  oranıyla çizdiği için görüntü doğru yönde ve doğru oranda çıkar; yalnız ara ölçeklemeden dolayı dik
  görüntüde biraz çözünürlük kaybı olur (720p'de dikeyde yaklaşık %44). Tam çözünürlük için eklentinin
  çizicisinin değişmesi gerekir; 4.2'de yapılmadı.

## 2. Ses gidip geliyor, robotik

**Bulgu: kayıpta bekleme.** SFU bir ses paketi kaybolunca sonraki 3 paketi (60 ms) "belki gelir"
diye tutup sonra birden veriyordu (4.0'da 15'ten 3'e inmişti). Dinleyicinin titreşim tamponu bu
patlamaları gecikme sanıp kendini büyütür; sonuç daha çok gecikme ve tamponun sesi sıkıştırıp
uzatmasıyla gelen "robotik" ses. Opus paketleri birbirinden bağımsızdır, dinleyicinin tamponu
paketleri zaman damgasına göre sıralar: SFU'nun beklemesi yalnız zarar.

`voice_bench loss` (bir göndericinin önünde paket düşüren UDP vekili, 20 s):

| Bekleme | Kayıp | En uzun boşluk | 100 ms'yi aşan boşluk | Gecikme p99 | Titreşim |
|---:|---:|---:|---:|---:|---:|
| 3 paket (4.0) | %3 | 100 ms | 1 | 40,5 ms | 2,93 ms |
| 3 paket (4.0) | %10 | 140 ms | 7 | 60,5 ms | 4,26 ms |
| 1 paket | %3 | 60 ms | 0 | 1,2 ms | 0,15 ms |
| 1 paket | %10 | 80 ms | 0 | 1,8 ms | 0,17 ms |
| **0 (4.2)** | %3 | 60 ms | 0 | 2,1 ms | 0,21 ms |
| **0 (4.2)** | %10 | 80 ms | 0 | 3,3 ms | 0,15 ms |

0 seçildi: 1 ile aynı ölçüldü, üstelik geç gelen (sırası bozulmuş) paketi atmak yerine iletir;
dinleyicinin tamponu henüz çalmadıysa kullanır. Kalan boşluklar kaybın kendisi (kayıp paket 20 ms,
art arda iki kayıp 40 ms; ölçüm iki paket arası süreyi sayar).

**Yedekleme durumu (ölçülerek, testte denetlenir).**

- Görüntüde kayıp paketin yeniden istenmesi (NACK) ve ayrı akıştan yeniden gönderimi (RTX) iki
  yönde de açık: sunucu cevabında `nack` ve `rtx/90000` var; str0m izleyiciye giden paketleri
  saklar ve NACK'e cevap verir, gönderenden gelen kayıp için NACK gönderir. Görüntüde 30 paketlik
  sıralama beklemesi bu yüzden kaldı.
- Ses: Opus `useinbandfec=1` ve `usedtx=1` sunucu cevabında. Gönderen (libwebrtc) FEC'yi, SFU'nun
  RTCP alıcı raporlarında gördüğü kayba göre açar: **gönderen → sunucu** yolundaki kayıp FEC ile
  telafi edilir. **Sunucu → dinleyici** yolundaki kayıp göndericiye bildirilmez; orada FEC ancak
  gönderenin yolunda da kayıp varsa bulunur. LiveKit bunun için sunucuda RED (RFC 2198, her paketin
  içinde önceki bir-iki paket) üretir; str0m 0.11'de RED kodeği yok. Sonraki adım olarak not edildi
  (str0m'e RED desteği ya da RTP kipine geçiş gerekir).
- Bant tahmini (transport-cc) ses ve görüntüde açık; ses bütçeden önce düşülür (4.0).

**Bulgu: Android'de mikrofon ayarları uygulanmıyordu.** Ayarlar → Ses'teki yankı giderme, gürültü
bastırma ve otomatik ses düzeyi, `getUserMedia`'ya düz anahtarlar (`echoCancellation: true`, …)
olarak veriliyordu. flutter_webrtc'nin Android tarafı (`MediaConstraintsUtils.parseMediaConstraints`)
yalnız eski `mandatory`/`optional` biçimini okur: düz anahtarlar yok sayılıyordu. Telefon her durumda
motorun varsayılanıyla çalıştı (yankı giderme ve gürültü bastırma açık; kapatmak işe yaramıyordu).
Artık Android'de aynı ayarlar `optional` listesiyle de gider (`googEchoCancellation`, …). Masaüstü
düz anahtarları okuyor (doğrulandı), web standart anahtarları.

Android'de yankı giderme telefonun donanımındaki ile yapılıyor (flutter_webrtc varsayılanı,
Android 10+); donanım yankı gidericisi olan telefonda libwebrtc kendi yankı gidericisini kapatır.
Bazı telefonların donanım yankı gidericisi zayıftır (hoparlörde görüntülü aramada yankı). Bunu
değiştirmek (yazılım yankı gidericisine geçmek) cihazda karşılaştırma ister; 4.2'de değiştirilmedi.

## 3. Bağlantı kalitesi göstergesi

Kendi bağlantının göstergesi (uygulamanın `getStats`'ından sinyal çubukları ve ayrıntı penceresi)
4.0'dan beri vardı. 4.2'de **her katılımcının** bağlantısı görünür: sunucu her peer bağlantısını
2 saniyede bir ölçer (str0m: gidiş-dönüş süresi, iki yönde paket kaybı, ICE durumu) ve odaya
`voice.quality {room, user, quality}` gönderir; `voice.state` de değeri taşır (PROTOCOL §10.4).

| Seviye | Ne zaman |
|---|---|
| iyi | kayıp < %2 ve gidiş-dönüş < 250 ms |
| orta | kayıp %2–8 ya da gidiş-dönüş 250–500 ms |
| zayıf | kayıp ≥ %8, gidiş-dönüş ≥ 500 ms ya da ICE koptu |

Değerler birkaç rapor boyunca yumuşatılır; "zayıf"a düşüş hemen, diğer değişiklikler iki raporda
bir (göz kırpmasın) bildirilir. Eşikler: Opus birkaç yüzde kayba kadar temiz kalır; konuşma tek
yönde 150 ms'ye (ITU-T G.114), yani yaklaşık 300 ms gidiş-dönüşe kadar doğal kalır. Uygulama
katılımcı listesinde her kişinin yanında çubuk gösterir; görüntü kutusunda ve kişi kutusunda
yalnız orta ve zayıf görünür. "Tek taraf duymuyor" ya da "kesiliyor" denince kimin bağlantısının
sorunlu olduğu artık ekrandan görülür.

Test: `the_room_hears_each_connections_quality`, `voice::tests::connection_quality_levels`.

## 4. Kısıtlı ağlar: TURN 443'ten (TLS)

Görüşme UDP 50000'den, olmazsa aynı portun TCP'sinden, olmazsa 3478'deki TURN'den kurulur. Yalnız
HTTPS'e izin veren ağlarda (şirket, otel, bazı mobil operatörler) üçü de kapalıdır: görüşme hiç
kurulmaz ya da ağ değişince kopar ve geri gelmez. 4.2'de TURN TLS üzerinden de çalışır:

- `tls.mode = "auto"` (magnupd 443'ün sahibi): HTTPS portu paylaşılır. TLS el sıkışmasından sonra
  istemcinin gönderdiği ilk bayta bakılır: STUN/TURN iletisi 0x00 ya da 0x01 ile başlar, HTTP bir
  harfle, HTTP/2 "P" ile. TURN bağlantıları TURN sunucusuna, gerisi web sunucusuna gider (bayt geri
  konur). Uygulamalar `voice.join` cevabında `turns:ALANADI:443?transport=tcp` alır.
- Ters vekil arkasında (`tls.mode = "proxy"`, resmi sunucu): `voice.turn_tls_port` ile ayrı bir TLS
  dinleyicisi açılır (alan adının sertifika dosyaları; değişince yeniden okunur). Ayrıntı ve Caddy
  için yapılacaklar: [SUNUCU-KURULUM.md](SUNUCU-KURULUM.md) "TURN'ün TLS hâli".

Test: `turn::tests::the_https_port_tells_turn_from_http` (TURN iletisi TURN sunucusundan 401 alır,
HTTP isteği eksiksiz web sunucusuna geçer).

## 5. Android'de gelen arama çalmıyor

Uygulamanın her durumu ayrı ayrı izlendi. Dört ayrı neden bulundu; ilk ikisi "Arka planda hep bağlı
kal" açık bir telefonda (proje sahibinin telefonu) doğrudan sonuç veriyor.

### 5.1 Uygulama son uygulamalardan kapatılınca: motor ölüyor, bağlantı açık kalıyordu

Flutter motoru `MainActivity`'ye aitti. Uygulamayı son uygulamalardan kaydırıp kapatmak etkinliği
yok eder, motor ve Dart tarafı onunla gider. Ama "hep bağlı kal" (ya da görüşme) için çalışan ön plan
hizmeti süreci yaşatır ve sürecin içindeki Rust çekirdeği (`magnup-core`, `magnup_init` ile süreç
başına bir kez açılır) sunucu bağlantılarını açık tutmaya devam eder (20 s'de bir `ping`). Sonuç:

- sunucu telefonu çevrimiçi görür, `call_targets` açık bağlantısı olan oturumun telefonuna arama
  bildirimi göndermez;
- `call.ringing` çekirdeğin kuyruğuna düşer, kuyruğu okuyacak Dart kodu yoktur: **hiçbir şey çalmaz**
  (mesaj bildirimleri de durur);
- uygulama yeniden açılınca yeni Dart tarafı `connect` der; çekirdek "zaten bağlı" diye bir şey yapmaz,
  `ready` bir daha gelmez (uygulama bağlanıyor gibi görünür).

Düzeltme:

- Motor sürecin olur (`AppEngine.kt`): `MainActivity.provideFlutterEngine` onu oradan alır, etkinlik
  gidince motor kalır, Dart çalışmaya devam eder. `magnup/android` kanalının etkinlik gerektirmeyen
  yöntemleri (arama bildirimi, arama anahtarları, arka plan hizmeti, dil, ağ değişimi izleme) etkinlik
  yokken de cevaplanır.
- Etkinlik yeniden açılınca motor zaten çalışıyorsa bildirim düğmesi (Yanıtla/Reddet) hemen Dart'a
  iletilir (eskiden yalnız açılışta soruluyordu).
- Çekirdek zaten çalışırken başlayan yeni bir Dart tarafı (`magnup_init` 1 döndürür) kuyruğu boşaltır,
  bağlantıları kesip yeniden kurar: `ready` gelir.

### 5.2 Uygulama açıkken bile: kaçırılan "arama bitti" hattı kilitliyordu

`_callRinging` bir arama (`call`) zaten kayıtlıysa yeni `call.ringing`'i sessizce yok sayıyordu
("sunucu ikinci aramayı zaten reddeder"). Bir arama `call.state ended` ile biter; bu olay bağlantı tam o
sırada kopukken (arka planda Doze, ağ değişimi, ekran kilidi) kaybolursa `call` **sonsuza kadar**
kayıtlı kalıyordu. Cevaplanmış bir aramada çalma kartı da görünmediği için kullanıcı bir şey fark
etmiyor; sonraki **her** arama, uygulama ön plandayken bile, sessizce düşüyordu ve kendisi arayınca
"Zaten bir aramadasın" görüyordu. Ancak uygulamayı tamamen kapatıp açmak düzeltiyordu.

Düzeltme (sunucunun söylediği esas alınır):

- Sunucu yalnız o sunucuda aramada olmayan kişiyi çaldırır. Aynı hesaptan başka numaralı bir
  `call.ringing` gelirse eldeki arama bitmiş demektir: yeni arama çalar.
- Başka hesaptaki arama: çalan arama 60 s'den eskiyse, cevaplanmış arama 15 s'den eskiyse ve odasında
  değilsek bitmiş sayılır.
- Bağlantı geri gelince (`ready`): cevaplanmış arama sunucunun `voice_active` bilgisiyle, çalan arama
  sunucunun `ready`'den hemen sonra yinelediği `call.ringing` / `call.state ringing` ile doğrulanır
  (4.0+ sunucularda); doğrulanmayan arama kalkar.
- Çalan bir arama, bitişi hiç gelmese de 60 s sonra kendiliğinden durur; kendimiz ararken eski bir
  arama artık engel olmaz.

Testler: `app/test/call_flow_test.dart` (beş yeni test; ilki düzeltmeden önce kalıyor).

### 5.3 Bildirim izni kapalıysa: hiçbir şey, sessizce

Arka plandayken gelen arama, tam ekran arama bildirimiyle (`IncomingCall.show`) çalar. Android 13+'te
bildirim izni verilmemişse, Magnup'ın bildirimleri ya da "Gelen aramalar" türü kapatılmışsa bildirim
hiç çıkmıyor, uygulama da bunu bilmiyordu. Artık:

- `call.show` bildirimin gerçekten çalıp çalamayacağını döndürür; çalamıyorsa uygulama kendi zil
  sesini çalar;
- Ayarlar → Bildirimler → Telefon'da "Gelen aramalar çalamaz" uyarısı çıkar ve dokununca sistemin
  bildirim ayarları açılır (`notif.state`, `notif.open`).

### 5.4 Uygulama kapalıyken: resmi sunucu telefonu uyandıramıyor

Uygulaması kapalı (bağlantısı olmayan) telefon ancak push ile çalar. chat.magnup.com'un bildirim ağ
geçidinde (`magnup-push`) Firebase anahtarı yok (`/etc/magnup-push/firebase.json`): FCM'e hiçbir şey
gidemez. Sunucu bunu bilmiyordu, arayana "çalıyor" diyor, aranan hiçbir şey görmüyordu. Artık:

- ağ geçidi `GET /v1/status` ile ne gönderebildiğini söyler (`{"fcm", "wns", "version"}`) ve anahtar
  yokken uyandırmaya `503 {"error":"fcm"}` cevabı verir (eskiden 502);
- sunucu bunu on dakikada bir ve her uyandırma cevabında öğrenir; `push.register` cevabında
  `call_push` (`ok`, `no_fcm`, `no_gateway`, `unreachable`, `unknown`) ve yeni `push.status` yöntemiyle
  uygulamaya söyler (PROTOCOL §13);
- uygulama Ayarlar → Telefon'da "chat.magnup.com: uygulama kapalıyken arama gelmez" ve nedenini
  (Firebase anahtarı yok, "Arka planda hep bağlı kal" açık kalsın) gösterir;
- `call.start` cevabı `push` alanı taşır; aranan çevrimdışıysa ve hiçbir telefonu uyandırılamıyorsa
  arayan konuşma penceresinde "uygulaması kapalı ve bu sunucu telefonunu uyandıramıyor" görür.

Testler: `apps_hear_when_call_pushes_cannot_ring` (sunucu), `status_and_fcm_off_without_a_key`
(ağ geçidi).

### 5.5 Bakılıp neden olmadığı görülenler

- "Beni kim arayabilir?" (`privacy.calls`): varsayılanı `everyone`; `contacts`/`nobody` ya da engel
  durumunda `call.start` arayana `forbidden` döner ve arayan "aramaları kabul etmiyor" görür. Sessiz bir
  düşme yok; çalmamanın nedeni değil.
- `IncomingCall.kt`: kanal yüksek önemli, tam ekran amaç ve CallStyle (Android 12+), sistem CallStyle'ı
  reddederse düz bildirim. Tek eksik izin/kanal kapalıyken sessiz kalmasıydı (5.3).
- Sunucu `call.ringing`'i kişinin bütün bağlantılarına gönderiyor, bağlanan bağlantıya çalan aramayı
  `ready`'den sonra yineliyor (4.0); testler (`one_to_one_calls`,
  `calls_reach_closed_apps_and_the_caller_joins_early`) geçiyor.

## 6. Telefonda görüşme küçük pencerede (resim içinde resim)

Görüşmede ya da odada bir görüntü varken (kamera, karşı tarafın kamerası ya da ekran paylaşımı)
uygulamadan çıkılınca (ana ekran tuşu, hareket) Android uygulamayı küçük pencereye alır: Android 12+
`setAutoEnterEnabled`, 8–11 `onUserLeaveHint`. Küçük pencerede yalnız karşı tarafın görüntüsü (yoksa
paylaşılan ekran, o da yoksa birinin kamerası) ve adı görünür (`PipLayer`). Küçük pencere açıkken
etkinlik "duraklamış ama görünür" (Flutter: `inactive`) olduğu için kamera ve görüntüler kapanmaz;
pencere kapatılınca eskisi gibi arka plana geçilir (ses sürer, görüntüler durur).

## Uyumluluk

Hepsi `magnup/1` içinde ekleme. 4.0/4.1 uygulamaları `voice.quality`'yi ve `call_push`'u yok sayar,
`turns:` adresini bilmeyen istemci kullanmaz. 4.2 uygulaması 4.1 sunucusunda: kalite göstergesi yok,
"push ile çalamaz" uyarısı yok (alan gelmez), gerisi aynı. Ağ geçidi 4.1 ise `/v1/status` yoktur:
sunucu durumu `unknown` sayar, uyarı göstermez. Görüntü yönü ve ses düzeltmesi sunucuda: **4.2
sunucusu eski uygulamalarla da** yan görüntüyü ve ses beklemesini düzeltir.

## Sunucuda yapılacaklar (resmi sunucu)

1. `magnup-push` 4.2'ye güncellenir (önce), sonra `magnupd`.
2. Push ile arama için Firebase hizmet hesabı anahtarı: `/etc/magnup-push/firebase.json`
   (`magnup-push` kullanıcısı okuyabilmeli), sonra `systemctl restart magnup-push`. Günlükte
   `Firebase projesi: …` görülmeli; uygulamada Ayarlar → Telefon'daki uyarı kaybolur.
3. İsteğe bağlı TURN-TLS: [SUNUCU-KURULUM.md](SUNUCU-KURULUM.md) "TURN'ün TLS hâli" (`turn_tls_port`,
   sertifika dosyaları, güvenlik duvarında 5349/tcp).

## Burada doğrulanamayanlar (cihaz ve gerçek sunucu ister)

- Android'de uygulama kapatılınca (son uygulamalar) aramanın çalması; motorun etkinlikten sonra
  yaşaması ve kanalın etkinliksiz cevap vermesi (Kotlin derlendi; telefonda denenmedi).
- Kilitli ekranda, Doze'dayken bağlantı üzerinden gelen aramanın gecikmeden çalması.
- Resim içinde resim: telefonlarda giriş, küçük pencerede kameranın açık kalması, Android 8–11.
- Masaüstünde dik telefon görüntüsünün doğru yönde ve oranda görünmesi (çizicinin kodu incelendi).
- Android'de yankı giderme/gürültü bastırma ayarlarının artık etkili olması (kapatınca fark).
- TURN-TLS'in gerçek libwebrtc ve tarayıcıyla, gerçek sertifikayla 443 ve 5349'dan kurulması.
- Kalite göstergesinin gerçek kayıplı ağda (ör. telefonda zayıf mobil veri) "orta/zayıf" göstermesi.
