# Medya testleri: gerçek Chrome ile ses ve görüntü ölçümü (4.2.1)

Tarih: 2026-12-24 · Dal: `v421-media` · Araç: [tools/e2e/](../tools/e2e/README.md) ·
Önceki: [GORUSMELER-4-2.md](GORUSMELER-4-2.md)

Proje sahibinin şikâyetleri: ses gidip geliyor/robotik, görüşme kopuyor, gecikme veya yankı, tek taraf
duymuyor; 4.2.0'dan sonra "Android'den ses karşıya hiç gitmiyor" (karşı taraf web'di). 4.2'ye kadarki
ölçümler sunucunun içindeki str0m eşleriyle yapılmıştı; gerçek bir tarayıcının titreşim tamponu,
kodlayıcısı ve bant tahmini hiç ölçülmemişti. Bu belge gerçek libwebrtc ile yapılan ölçümleri, bulunan
kök nedenleri ve düzeltmeleri anlatır.

## 1. Yöntem

- Yerel `magnupd` (hata ayıklama derlemesi, geçici veri klasörü), başsız Google Chrome 158
  (`--use-fake-device-for-media-stream`, sahte mikrofona `speech.py`'nin konuşmaya benzer sinyali,
  sahte kamera 1280×720).
- Katılımcılar `tools/e2e/client/client.js`: uygulamanın `voice.dart` akışının aynısı (dört hat,
  simulcast, `voice.offer` etiketleri, sıralı sinyalleşme, DTX, `voice.layers`).
- Gerçek web uygulaması (`flutter build web`) gelen arama akışında: giriş, çalma kartı, Yanıtla'ya
  tıklama, uygulamanın kendi RTCPeerConnection'ının `getStats`'ı.
- Ağ bozulması: makinede `tc`/`netem` yok; `relay.py` bir katılımcının bütün paketlerini (iki yön)
  aktarır: kayıp, ardışık kayıp, gecikme, titreşim, sıra bozma, bant sınırı (200 ms kuyruk), kesinti.
- Her saniye `getStats`: ses için gizleme (concealment), hızlandırma/yavaşlatma, tampon gecikmesi,
  kayıp; görüntü için kare hızı, donma sayısı ve süresi, düşen kare, anahtar kare; aday çifti, RTT,
  gönderme bant tahmini.
- "Gizleme %" = dinleyicinin titreşim tamponunun eksik paket yerine uydurduğu sesin (sessiz olanlar
  hariç) duyulan sese oranı: robotik/kesik sesin doğrudan ölçüsü.
- Önce: yayındaki 4.2.0 sunucusu (`magnupd 4.2.0`). Sonra: bu daldaki sunucu. Aynı makine, aynı Chrome.
  Makine 2 çekirdek, başka işlerle paylaşılıyor: her satırda yük ~1 iken alınan sonuç verildi; yükün
  3'ü aştığı ölçümler tekrarlandı.

## 2. Sonuçlar (önce → sonra)

Ses: iki yön ayrı (bozulma B'nin yolunda; "A→B" B'nin indirme yolu, "B→A" B'nin yükleme yolu).

| Senaryo | Ölçü | 4.2.0 | 4.2.1 |
|---|---|---:|---:|
| Temiz sesli görüşme | gizleme | %0 / %0 | %0 / %0 |
| %1 kayıp | gizleme B→A / A→B | %1,18 / %0,35 | %0 / %0 |
| **%5 kayıp** | gizleme | **%4,47 / %4,44** | **%0,55 / %0,03** |
| **%10 kayıp** | gizleme | **%7,59 / %10,72** | **%0,97 / %0,05** |
| %5 ardışık kayıp (ort. 3 paket) | gizleme | %7,65 / %4,04 | %3,05 / %1,40 |
| Titreşim 40–100 ms | gizleme, tampon | %0, ~90 ms | %0, ~95 ms |
| Sıra bozma + %2 kayıp | gizleme | %2,68 / %2,26 | %0 / %0 |
| 300 kbit/s bağlantı | ses gizleme | %0,32 | %0 |
| 3 s kesinti (görüntülü) | ses dönüşü | 0,5–0,6 s | 0,5–0,7 s |
| 12 s kesinti | görüşme düşmedi, ses dönüşü | evet, 0,6 s | evet, 0,7 s |
| ICE-TCP, TURN-UDP, TURN-TCP | gizleme | %0 | %0 |
| 4 kişilik oda + 2 kamera | gizleme | %0–0,1 | %0 |
| Susturma aç/kapa (2 s'de bir) | gizleme | %4,9–7,1 | %0,7 (uygulama), %0 (iz açık) |
| Sesli görüşmede dinleyiciye boş dolgu | | ~105 paket/s, ~90 kbit/s | 0 |
| **Web uygulaması gelen sesi çalıyor mu** | çalınan örnek | **0 (hiç)** | ~400 000 / 8 s |

Görüntü:

| Senaryo | Ölçü | 4.2.0 | 4.2.1 |
|---|---|---:|---:|
| Görüntülü görüşme, ilk 8 s | donma | 1 × 2,8 s | 0 |
| Görüntülü görüşme, sonrası | donma | 0 | 0 |
| Sonradan katılan (4 kişilik oda) | ilk görüntü / donma | 4,2 s / 2,5 s | 1,3 s / 0 |
| 3 s kesinti | indirme yolu donma (kesinti dahil) | 7,6–8,1 s | 3,3–3,5 s |
| 3 s kesinti | yükleme yolu donma (kesinti dahil) | 3,8–5,7 s | 4,3–4,5 s |
| 1 Mbit/s bağlantı | donma | 1,3 s (11 anahtar kare) | 0,7 s |
| 300 kbit/s bağlantı | indirme yolu görüntü | 5 kare/s, donmalı | çoğunlukla duraklatılmış (ses önce) |
| Dik telefon kamerası (CVO 90°) | izleyicide | dik (4.2'de düzeltilmişti) | dik |
| Ekran paylaşımı 1080p | donma | 0,2–0,3 s | yük 1 iken aynı; yük 4'te 5 s (işlemci) |

Gerçek web uygulamasında gelen arama (telefon 390 px ve masaüstü 1280 px): çalma ekranı, Yanıtla /
Kamerasız yanıtla / Görüntülü yanıtla / Reddet ekranda; Yanıtla'ya tıklanınca arama `active`, iki
yönde ses; Reddet → `declined`; arayan vazgeçince çalma ekranı kalkıyor. 4.2.0 ve 4.2.1 web derlemesinde
düğmeler çalışıyor; masaüstü/telefon için ayrı bir "düğme yok" hatası web'de görülmedi.

## 3. Kök nedenler ve düzeltmeler

### 3.1 Web uygulaması karşı tarafın sesini hiç çalmıyordu (en ağır hata)

Tarayıcıda uzak bir ses izi ancak bir `<audio>`/`<video>` öğesine bağlanırsa çalar. `voice.dart`
ses izlerini yalnız listeye koyuyordu (masaüstü ve Android'de libwebrtc kendisi çalar, web'de
çalmaz). Ölçüm: web uygulamasının bağlantısında paketler geliyor (`packetsReceived` artıyor),
`totalSamplesReceived` = 0, sayfada hiç ses öğesi yok. **Web'deki herkes görüşmelerde ve odalarda
kimseyi duymuyordu.** Proje sahibinin "Android'den ses gitmiyor" denemesinde karşı taraf web'di:
Android web'i duyuyordu, web Android'i (ve herkesi) çalmıyordu.

Düzeltme (`voice.dart`, yalnız web): her gönderenin akışı için gizli bir oynatıcı
(`RTCVideoRenderer`, flutter_webrtc web'de bir `<audio>` öğesi açar); kişi başı ses düzeyi ve
susturma oynatıcıya da uygulanır; odadan çıkınca kapatılır. Ölçüm: 8 saniyede ~400 000 örnek
çalındı, gizleme %0 (telefon ve masaüstü genişliği, sesli ve görüntülü).

### 3.2 Kayıpta ses: sunucudan dinleyiciye giden yol korumasızdı

Opus'un kendi FEC'i yalnız gönderenin yolundaki kaybı (sunucunun alıcı raporlarından) bilir; sunucudan
dinleyiciye giden yoldaki kayıp göndericiye hiç ulaşmaz. Üstelik ölçüm FEC'in gönderen yolunda da az
işe yaradığını gösterdi (%5 kayıpta gizleme %3,4–3,7; FEC'li paket ancak kaybolanın oynatma anı
geçtikten sonra geliyor). Sunucusuz, iki Chrome arasında aynı yolda karşılaştırma (`p2p_ref`):
yalnız Opus %5 kayıpta %3,72, **Opus + RED** %0,31; %10'da RED %1,06. LiveKit'in de kullandığı yol RED.

Düzeltme: **RED (RFC 2198)**.
- str0m 0.11.1 RED'i bilmiyor. `third_party/str0m` altına alındı (MIT/Apache-2.0); tek değişiklik
  `Codec::Red` (SDP'de `red/48000/2`, Opus gibi paket başına bir kare). İşaretli: `MAGNUP:`. (5.1.1'de
  ikinci bir değişiklik eklendi: kayıp görüntü paketi için bekleme süresi, §7.)
  Kök `Cargo.toml` `[patch.crates-io]` ile kullanılır. **Bağımlılık değişikliği: proje sahibinin
  onayı gerekir** (aşağıda).
- Sunucu RED'i ses hatlarında önerir, SDP'ye libwebrtc'nin istediği `a=fmtp:63 111/111` satırını
  ekler ve RED'i ilk sıraya koyar: gönderen (tarayıcı, Android, masaüstü libwebrtc) yükleme yolunda
  kendisi RED gönderir.
- Dinleyiciye giden her ses paketi **önceki iki kareyi** de taşır: gönderenin RED blokları ile
  sunucunun o hatta ilettiği son karelerden birleştirilir (art arda iki kayıp da duyulmaz). RED'i
  bilmeyen dinleyiciye düz Opus gider (birincil kare çıkarılır). 60 ms'den eski kare (DTX duraklaması
  ötesi) eklenmez.
- Bedel: konuşan bir kişinin sesi dinleyiciye ~120 kbit/s (önce ~55); susan kişi DTX ile ~0. Bütçede
  ses hattı 40 yerine 64 kbit/s sayılır. Titreşim tamponu RED'de ~20 ms büyür (Chrome'un kendi
  davranışı).
- Ayar: `[voice] red = true` (varsayılan). `false` eski davranış.

Sonuç: %5 kayıpta %4,5 → %0,03–0,55, %10'da %8–11 → %0,05–0,97. Kalan, gönderenin kendi RED'inin
tek bloklu olmasından (yükleme yolunda art arda iki kayıp).

### 3.3 Sesli görüşmede her dinleyiciye ~90 kbit/s boş dolgu

str0m, bant tahmini için "istenen hız"a kadar dolgu (RTX boş paket) gönderir. Görüntü yokken istenen
hız ses bütçesine eşitlenmişti; DTX sessizliğinde ses neredeyse sıfır olunca fark dolguyla
dolduruluyordu: saniyede ~105 boş paket, sesin kendisinden fazla. Zayıf mobil bağlantıda bu fazladan
yük kayba yol açar. Düzeltme: görüntü yokken istenen hız 0 (dolgu yok). Görüntü varken de yoklama
tahminin %85'iyle sınırlandı: 1 Mbit/s bağlantıda dolgu (~420 kbit/s) ile görüntü birlikte
yönlendiricinin kuyruğunu taşırıyor, her anahtar karede 3–4 s donma oluyordu (0,7 s'ye indi).

### 3.4 Susturma ve bas-konuş: son hece vızıltıya dönüyordu

Uygulama susturunca izi göndericiden kaldırıyor (`replaceTrack(null)`, karar 0053 §B.1), sunucu da
`voice.mute` gelir gelmez sesi kesiyordu. Paketler kelimenin ortasında kesilince dinleyicinin tamponu
son sesi uzatarak "uydurur": her susturmada ~250 ms vızıltı (gizleme %5–7). Düzeltme: uygulama önce
120 ms sessizlik gönderir (iz `enabled=false`), sonra izi kaldırır; sunucu susturulan mikrofonu 300 ms
daha iletir. Sonuç %0,7 (iz açık kalsa %0). Paket tasarrufu korunur.

### 3.5 Kesintiden sonra görüntü 4–5 s geç dönüyordu

İki neden: (1) dinleyici kesintide kaçırdığı saniyelerce eski paketi NACK ile istiyor, sunucu hepsini
yeniden gönderiyor, yeni anahtar kare bu eski paketlerin arkasında kuyrukta bekliyordu. Video
yeniden gönderimi artık en fazla 1 s eski paket için. (2) Gönderen kesintide üst katmanları
kapatınca sunucu istenen katmanın anahtar karesini bekleyip alt katmanın hazır anahtar karesini
atıyordu: iletilen katman 400 ms'dir susmuşsa alt katmanın anahtar karesine hemen geçilir.
İndirme yolundaki donma 7,6–8,1 s → 3,3–3,5 s (kesintinin kendisi 3 s).

### 3.6 Görüşmenin ilk saniyelerinde ve sonradan katılanda 3 s donma

Bant tahmini ilk saniyede ses hızına yakın başlıyor (~100 kbit/s); sunucu ilk görüntüyü hemen
duraklatıyor, "3 s'den önce geri gelmez" kuralı yüzünden görüntü 3 s donuyordu. Yeni açılan
görüntü ilk 5 s en düşük katmanıyla, tahmine bakılmadan iletilir (sonra eski kurallar). Sonradan
katılanın ilk görüntüsü 4,2 → 1,3 s, ilk 8 s'deki donma 2,8 s → 0.

### 3.7 Ölçülüp sorun olmadığı görülenler

- DTX: temiz ağda ve titreşimde gizleme %0; kapalıyken fark yok. Açık kaldı.
- Ses tutmama (4.2): sıra bozma senaryosunda sorun yok.
- ICE-TCP, TURN-UDP, TURN-TCP: temiz, kopma yok. 12 s kesintide istemci ICE'ı yeniden başlatıyor,
  görüşme düşmüyor.
- Dik telefon görüntüsü (CVO): izleyicide dik (240×320). 4.2'deki düzeltme çalışıyor.
- Ortada katılan için yeniden anlaşma (renegotiation): 4 kişilik odada sonradan katılan 0,4 s'de
  bütün izleri aldı.

## 4. Android'den giden sesin sunucu tarafı (tek yönlü ses)

`crates/magnupd/tests/voice.rs` `android_shaped_senders_are_heard`: Android uygulamasının
(flutter_webrtc/libwebrtc) teklifine benzeyen str0m göndericileri bir odada konuşur; RED alan ve
almayan iki dinleyici her karenin gelişini ve içeriğini denetler. Denenen biçimler:

1. Opus 111 (`minptime=10;useinbandfec=1`) + RED 63 (`111/111`), standart uzantı kimlikleri
   (1 ses düzeyi, 2 abs-send-time, 3 transport-cc, 4 mid, 10/11 rid, 13 CVO), dört sendonly hat
   ve etiketleri, düz Opus gönderir;
2. aynısı, RED gönderir;
3. Opus 109 + RED 100, karışık uzantı kimlikleri (5, 12, 7, 9…), RED gönderir;
4. RED yok, ses düzeyi ve abs-send-time uzantısı yok, yalnız mikrofon hattı, `tracks` yok.

Hepsinde iki dinleyici de ≥50 kare aldı, kare içerikleri bozulmadı, RED alana RED, almayana düz Opus
gitti; sunucunun cevabı RED'i öne koydu. Sunucu tarafında Android'e özgü bir kesinti bulunmadı. Şikâyetin
web tarafı §3.1; Android'in mikrofonu (yakalama, ses modu) ayrıca Android tarafında incelenmeli.

## 5. Açık kalanlar

- **Onay:** str0m'in depoya alınıp yamalanması (bağımlılık kaynağı değişikliği). Seçenekler: (a) bu
  hâliyle kalır (küçük, işaretli yama; güvenlik yamaları elle taşınır); (b) str0m 0.24+'ya yükseltme
  (RED orada var; ama DTLS ve kripto katmanı değişmiş, SFU'nun API'ye taşınması büyük iş); (c) RED'siz
  (yukarıdaki kayıp sonuçları geri gelir). Öneri: (a), 4.3'te (b) değerlendirilir.
- 300 kbit/s gibi çok dar bağlantıda görüntü çoğunlukla duraklatılıyor (ses önce). RED'in iki bloğu
  burada payı artırıyor; dar bağlantıda RED derinliğini 1'e indirmek denenebilir.
- Yükleme yolunda art arda kayıp: gönderenin kendi RED'i tek bloklu (Chrome varsayılanı).
- Masaüstü ve Android'in gerçek cihazlarda ölçülmesi (bu ölçümler Chrome'la; Android ve masaüstü aynı
  libwebrtc'yi kullanır ama ses aygıtı, yankı giderici ve işlemci farklı).
- Yankı: web'de artık uzak ses çaldığı için tarayıcının yankı gidericisi devrede; hoparlörle
  denenmeli.

## 6. Nasıl çalıştırılır

[tools/e2e/README.md](../tools/e2e/README.md). Kısaca:

```bash
cargo build -p magnupd
python3 tools/e2e/run.py --list
nice -n -10 python3 tools/e2e/run.py call_voice loss5 loss10 blackout bw1000_video --out sonuc.json
python3 tools/e2e/run.py webui_call --web app/build/web
```

## 7. Ekran paylaşımının takılması (5.1.1, 2026-12-27)

**Şikâyet:** web'den ekran paylaşırken görüntü bazen takılıyor.

**Neden önceki ölçümde görülmedi:** `run.py screen` durmadan değişen yapay bir resim paylaşıyordu. Gerçek
paylaşım öyle değil: sayfa durur, sonra birden değişir. `tools/e2e/screen_share.py` `getDisplayMedia` ile
gerçek bir sekme paylaşır; sayfanın üstündeki şeritte çizildiği an yazılıdır, izleyen onu okur. Böylece
izleyenin ne kadar geride kaldığı ölçülür.

**Kök neden (sunucu, `voice.rs` `allocate`):**

1. Duran ekran az veri gönderir, izleyenin bant tahmini düşer (temiz ağda 150–300 kbit/s'ye). Sayfa değişince
   sunucu "sığmaz" deyip paylaşımı duraklatıyor, geri dönmesi tahminin büyümesini bekliyordu.
2. Seyrek ve büyük kareler tek başına bir saniyelik hız sayılıyor, ekran olduğundan pahalı görünüyordu.
3. Üst kaliteye geçiş, tam kare 1 saniyede gelmezse iptal edilip yeniden başlıyordu.
4. "Az önce istendi" diye atlanan tam kare isteği unutuluyordu.

5. **Kalıcı donma (medya kütüphanesi, `third_party/str0m`):** paylaşandan sunucuya gelirken kaybolan bir
   paket için 30 *kare* bekleniyordu. Kamerada bu 1 saniyedir; arada bir kare gönderen ekranda 10–30 saniye
   ya da daha uzun. Artık en çok 1 saniye beklenir, tam bir kare (VP8 anahtar kare) ise hiç beklemez.
   Aynı yerde, geç gelen paketten sonra bir karenin iki kez iletilmesi de düzeldi. Kameralar için de
   geçerlidir. Birim testleri: `buffer_rx.rs`, "MAGNUP" işaretli.

**Yeni kural:** ekran ancak hat gerçekten doluysa (kayıp %8'in ya da gidiş-dönüş en iyi değerin 120 ms
üstünde) ve yetersizlik sürüyorsa duraklar; dinlenip yeniden denenir. Kaybı ve gecikmesi olmayan bir hatta
4 saniye düşük kalan tahmin, hattın önceden taşıdığı değere geri alınır. Kameraların kuralları değişmedi.

| Senaryo (izleyenin en uzun donması, saniye) | 5.1.0 | 5.1.1 |
|---|---:|---:|
| Temiz ağ, saniyede bir değişen sayfa | 0,6–8 (8: hiç görüntü yok) | 1,5–2,4 |
| Temiz ağ, kaydırılan metin | 2,6–10,1 | 0,9–1,1 |
| Başka pencereden dönüş | 9,2–9,5 | 1,1–1,9 |
| Paylaşanın ağı 2 s kesildi (kesinti dahil) | 11,5–20 (20: geri gelmedi) | 1,5–4,5 (12 deneme) |
| İzleyende paket kaybı | 2,0–3,5 | 2,2–4,7 |
| İzleyenin hattı aniden 1 Mbit/s'ye düştü | 3,2–10,0 | 3,9–5,6 |
| İzleyende 300 kbit/s | 23 (duraklatılmış, ses önce) | 25 (duraklatılmış, ses önce) |

Birkaç tekrarın en küçüğü ve en büyüğü. 5.1.1 sütunu, 5. nedenin düzeltmesinden sonraki kodla ölçüldü.
Odaya katıldıktan sonraki ilk sayfa 3,4–4,5 saniyede geliyor; sonrakiler 1–1,5 saniyede.

Kameralı arama, 1 Mbit/s ve 300 kbit/s görüntülü arama ve dört kişilik oda 5.1.0 ile aynı.

**Bilinen sınırlar:** 1 Mbit/s'nin altında ekran birkaç saniye geriden gelebilir. Hat 300 kbit/s'ye *aniden*
düştüğü ilk saniyelerde seste kısa bozulma olabilir (25 saniyede %1,4–4; 5.1.0'da %0,3–1). Paket kaybında
ve ani hat düşüşünde birkaç saniyelik takılma sürüyor. Ölçümler başsız
Chrome ve 2 çekirdekli makineyle; gerçek kullanıcı ağında ve Safari/Firefox'ta denenmedi.
