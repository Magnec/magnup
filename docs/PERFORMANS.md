# Sunucu akıcılığı

Sürüm: magnupd 3.0, 3.2'de güncellendi · Karar: [0050 §I](kararlar/0050-surum-3-0-kapsami.md) ("kasma donma asla olmasın"),
[0052 §D](kararlar/0052-surum-3-2-kapsami.md) · 3.2 temizliği: [TEMIZLIK-3-2.md](TEMIZLIK-3-2.md)
· Ölçüm aracı: `crates/magnupd/examples/perf.rs`

Bu belge 3.0'da neyin ölçüldüğünü, neyin değiştiğini ve **bundan sonra yazılacak sunucu
kodunun uyacağı kuralları** anlatır.

1. [Nasıl çalışıyor](#1-nasıl-çalışıyor)
2. [Ölçüm](#2-ölçüm)
3. [Bulunan takılmalar ve çözümleri](#3-bulunan-takılmalar-ve-çözümleri)
4. [Saklama süresi ve süreli mesajlar](#4-saklama-süresi-ve-süreli-mesajlar)
5. [Dakika işleri](#5-dakika-işleri)
6. [Kurallar (yeni kod için)](#6-kurallar-yeni-kod-için)
7. [Ses ve görüntü (4.0)](#7-ses-ve-görüntü-40)

---

## 1. Nasıl çalışıyor

- Bütün veri **tek bir SQLite bağlantısında**, bir `std::sync::Mutex` arkasında
  (`App::db`). Aynı anda yalnızca bir iş veritabanını kullanır; kilidi uzun tutan herkesi
  bekletir.
- WebSocket istekleri (`api::dispatch`) tokio'nun **async iş parçacıklarında**, eşzamanlı
  (senkron) Rust koduyla çalışır. Kilit beklerken o iş parçacığı da bekler; sunucuda 2
  çekirdek varsa 2 iş parçacığı vardır. Bu yüzden **kilidi kısa tutmak** ve **uzun işi
  `spawn_blocking`'e vermek** akıcılığın iki temel kuralıdır.
- Dakika işi (`jobs::tick`) ve oyun saati (saniyede bir) `spawn_blocking` ile ayrı iş
  parçacıklarında çalışır.

## 2. Ölçüm

`examples/perf.rs` geçici bir klasörde büyük bir veritabanı kurar: **200 000 mesaj, 2 000 kişi,
200 kanal** (biri 2 000 üyeli `#genel`, diğerleri ~50 üyeli; kanalların yarısında 30 günlük
saklama süresi), 500 özel konuşma; mesajların bir kısmı alt başlıkta, tepkili ya da sabit.
Sonra en sık kullanılan istekleri sunucunun kendi yöntemleriyle (`api::call_as`) ölçer ve
saklama süresi geçişleri sırasında **başka bir iş parçacığı her milisaniye kilidi almaya
çalışıp en uzun bekleyişi kaydeder**: bir isteğin en çok ne kadar takılabileceği budur.
Ana sorguların planları (`EXPLAIN QUERY PLAN`) da yazdırılır.

```text
cargo run --release -p magnupd --example perf          # tam boy
cargo run --release -p magnupd --example perf -- 20000 # küçük
```

Sonuçlar (2 çekirdek, release, aynı makine; ortanca değerler):

| İş | 2.0 | 3.0 | 3.2 |
|---|---:|---:|---:|
| `msg.history` `#genel`, 50 mesaj | 7,8 ms | 2,9 ms | 0,9 ms |
| `msg.history` sessiz bir kanal, 50 mesaj | — | 3,0 ms | 0,9 ms |
| `msg.search` (tüm kanallar) | 116 ms | 5,7 ms | 2,7 ms |
| `channel.list` | 1,1 ms | 1,1 ms | 0,9 ms |
| `channel.join` `#genel` (2 000 üyenin listesi) | 96 ms | 19 ms | 7,5 ms |
| `msg.send` 2 000 üyeli kanala | **372 ms** | **1,0 ms** | 0,7 ms |
| `msg.send` 2 000 üyeli kanala, **2 000 kişi çevrimiçi** | — | 1,6 ms | 1,1 ms |
| `typing` 2 000 üyeli kanalda | 164 ms | 0,2 ms | 0,1 ms |
| `typing`, 2 000 kişi çevrimiçi | — | 0,7 ms | 0,5 ms |
| `inbox.activity` / `inbox.list` (eski) | — | 1,8 / 5,3 ms | 0,8 / 1,7 ms |
| `ready` (200 kanallı, hiç okumamış kişi) | 890 ms, tek kilitte, async iş parçacığında | 254 ms, `spawn_blocking`'de | ~205 ms |
| `ready` hazırlanırken **en uzun kilit bekleyişi** | ~890 ms | **34 ms** | 20–25 ms |
| Saklama süresi, ilk temizlik (55 514 mesaj) | 29 geçiş, 107 sn | 5 geçiş, 7 sn | 6 geçiş, 8–9 sn |
| Saklama süresi, **en uzun kilit bekleyişi** | **4 823 ms** | **55 ms** | ~100 ms |
| Dakika işi, yapacak iş yokken | 7,7 ms | 3–7 ms | 5 ms |

3.2 sütunu ve 3.0 sütunundaki "çevrimiçi" satırları 3.2 temizliği sırasında aynı makinede
ölçüldü ([TEMIZLIK-3-2.md](TEMIZLIK-3-2.md)); 3.0 değerleri 3.2 başlangıcındaki kodla yeniden
ölçülünce `ready` 223–307 ms, saklama süresinin en uzun bekleyişi 96–99 ms çıktı (bu makinede
o sırada başka derlemeler de vardı). `ready`'nin büyük kısmı okunmamış sayımı: hiç okunmamış
her kanalda en yeni 1000 mesajın satırı okunur (anma sayısı için metin gerekir).

Makinede başka derlemeler de çalıştığı için tek tek sayılar ±%30 oynar; büyüklük sırası
değişmez.

`typing` 3.0'da yalnızca çevrimiçi okuyuculara gider; ölçümde kimse bağlı olmadığı için bu
sayı en iyi durumdur. 2 000 kişi bağlıyken iş, aynı çerçeveyi 2 000 bağlantıya kuyruğa
koymaktır (veritabanı işi yok).

## 3. Bulunan takılmalar ve çözümleri

| Yer | Sorun | Çözüm |
|---|---|---|
| `api.rs` `send_message` (mesaj gönderme) | Kanaldaki her üye için mesaj ayrı ayrı kuruluyordu: üye başına ~6 sorgu, 2 000 üyede ~12 000 sorgu, kilit altında | `send_new`: mesaj bir kez kurulur ve bir kez JSON'a çevrilir; kişiye göre değişen tek şey (anketteki kendi oyu, özel konuşmanın adı) olduğunda kişi başına kurulur. Aynısı `post_with` (topluluk), süreli mesaj bildirim satırı |
| `api_push.rs`, `api_inbox.rs` `on_message` | Her mesajda her üye için kullanıcı adı sorgusu (anma var mı diye) ve engel sorgusu | Metinde `@` yoksa ad sorgusu yapılmaz; engel yalnızca ilgili kişi için sorulur |
| `api.rs` `typing` | Her tuş vuruşunda üye başına engel ve hedef adı sorgusu; okuma izni olmayan botlara da gidiyordu | Engelleyenler tek sorguda; kanal adı bir kez; yalnızca okuyabilenler (`store::readers`) ve çevrimiçi olanlar |
| `db.rs` `search` | FTS5 bütün eşleşmeleri verip hepsini sıralıyordu (sık bir kelimede on binlerce satır) | `ORDER BY f.rowid DESC` ve `f.rowid < ?`: FTS5 en yeniden başlayıp `LIMIT`te durur |
| `db.rs` `history`, `unread`, `last_message_id`, `thread_*` | İstatistik varken (ANALYZE) SQLite sessiz bir kanalın geçmişi için bütün tabloyu sondan başa okuyabiliyordu; `last_message_id` alt başlık süzgeci yüzünden kanalın her satırını okuyordu | Sorgular dizini adıyla ister (`INDEXED BY messages_channel` …); son mesaj `ORDER BY id DESC LIMIT 1` |
| `db.rs` `unread` (`ready`'de her kanal için) | Hiç okunmamış kanal baştan sona `LIKE` ile taranıyordu | En yeni 1000 okunmamış mesajla sınırlı (uygulamalar "99+" gösterir; PROTOCOL §31.2) |
| `api.rs` `ready_payload` | Bütün kanalların durumu tek kilitte ve async iş parçacığında hazırlanıyordu (büyük hesapta ~0,9 sn herkes bekliyordu) | `spawn_blocking`'de; kilit en çok ~5 ms tutulur, sonra bırakılıp 0,2 ms beklenir (`jobs::LOCK_SLICE`); arkadaş listesi tek sorgu (`db::peer_users`) |
| `api_inbox.rs` `unread` (`ready`'de) | Mesaj kutusunu hiç açmamış kişide katıldığından beri bütün mesajlar `LIKE` ile taranıyordu | Sunucunun en yeni 20 000 mesajına bakar (sayı zaten en çok 99). 3.2: aşağıdaki satır |
| `api_inbox.rs` `inbox.list` (3.2, karar 0052 §A) | Her açılışta katıldığın kanalların mesajları `LIKE` ile, kilit altında taranıyordu | Öğeler mesaj gönderilirken yazılır (`inbox_items`, `inbox_groups`, şema 32); listeler dizinden imleçle sayfa sayfa, okunmamış sayısı kısmi dizinden en çok 99 satır ([GELEN-KUTUSU.md](GELEN-KUTUSU.md)). 50 000 mesajlı ölçümde `inbox.activity` 1,8 ms, `inbox.chats` 0,2 ms, `inbox.unread` 0,1 ms, eski `inbox.list` 5,3 ms |
| `api_push.rs` `on_message`, `@everyone` | İzinli bir `@everyone` 2 000 üyeli kanalda her üye için ad sorgusu ve her seferinde yeniden derlenen cihaz sorgusu | Herkesi çağıran mesajda ad sorgusu yok, cihaz sorgusu önbellekte; kutu öğeleri tek seferde (`json_each`). Gönderim 2 000 kişilik kutuya yazmakla birlikte ~21 ms (bu iki düzeltmeden önce ~44 ms) |
| `api_privacy.rs` saklama süresi | Her dakika bütün kanalların bütün mesajları baştan; 2 000'lik tek parça, dosya silme kilit altında; "konunun yeni yanıtı var mı" alt sorgusu istatistik varken her satır için tabloyu baştan tarıyordu | [Bölüm 4](#4-saklama-süresi-ve-süreli-mesajlar) |
| `api_privacy.rs` süreli mesajlar | Silinen her mesaj için konuşmanın alıcıları baştan hesaplanıyordu | Konuşma başına bir kez (`broadcast_many`); 200'lük parçalar |
| `api_community.rs` `rewards_apply` (10 dakikada bir) | Her ödül × her kişi için "verildi mi" sorgusu; "mesaj sayısı" ölçüsü bütün mesaj tablosunu okuyordu | Verilenler ödül başına tek sorgu; `messages_from (from_id, deleted)` dizini sayımı dizinden yapar |
| Mesaj ve kişi silme | Mesaja bağlı `reports`, `reminders`, `push_pending` tablolarında dizin yoktu: silinen her mesaj için üçü de baştan taranıyordu; kişi silinince bütün mesaj tablosu (`from_id`) | Şema 28 dizinleri |
| `hub.rs` `send_users` | Kişi başına bağlantı kilidi | Kilit bir kez |
| `hub.rs` çerçeveler (3.2) | Her alıcı bağlantı için çerçevenin ayrı bir kopyası (2 000 kişiye 2 000 dize; kuyrukta bekleyenler de ayrı ayrı) | Çerçeve bir kez kopyalanır, bağlantılar aynı baytları paylaşır (`Utf8Bytes`); `send_new` herkese tek `send_users` çağrısıyla |
| Bütün istek sorguları (3.2) | `query_row` / `prepare` her çağrıda SQL'i yeniden derliyordu; rusqlite'ın önbelleği 16 deyimdi | `prepare_cached` ve `query_row_cached` (`db::CachedQuery`), önbellek 256 deyim. `msg.history` 2,9 → 0,9 ms, `inbox.list` 5,3 → 1,7 ms, `channel.join` 19 → 7,5 ms |
| `api.rs` `msg_history`, `msg_pins` (3.2) | Her mesaj için konuşmanın adı ayrı sorguyla (`channel_by_id`, kanal izin alt sorgularıyla) | Ad sayfa başına bir kez (`message_proto_in`) |
| `db.rs` `members` (3.2) | Sıralamada her karşılaştırmada iki ad küçültülüyordu (2 000 üyede ~40 000 kopya) | `sort_by_cached_key`: her ad bir kez |
| `api.rs` `msg_vote`, `api_games.rs` davet kartı (3.2) | 2 000 üyeli kanalda her oyda her okuyucu için oy sorgusu ve kanal sorgusu; oyun davetinde her okuyucu için `message_proto` (~6 sorgu) | Oylar bir kez okunur, oy vermemiş herkese aynı çerçeve; davet `broadcast_conv` ile bir kez |
| `api.rs` `ready_payload` (3.2) | Çevrimiçi her tanıdık için adı yeniden sorgulanıyordu | Ad zaten okunan satırdan |
| Dakika işi | Yedek, betik zamanlayıcıları (her biri 1 sn'ye kadar Lua) aynı sırada; bir dakikayı aşarsa tokio sonraki dakikaları arka arkaya çalıştırıyordu | [Bölüm 5](#5-dakika-işleri) |

Denetlenip sorunsuz bulunanlar: parola karma (argon2) zaten `spawn_blocking`'de; avatar,
logo, afiş ve emoji küçültme `spawn_blocking`'de; yüklemede yalnızca resim başlığı okunur;
dosya okuma/yazma `tokio::fs` ile; yedek ikinci bir salt okunur bağlantıyla (sunucu
çalışmaya devam eder); Lua betikleri ve hazır botlar `spawn_blocking`'de, HTTP beklerken
kilit tutulmaz; dışa aktarma `spawn_blocking`'de (yazarın mesajları artık dizinle bulunur).

## 4. Saklama süresi ve süreli mesajlar

- **Zaman dizinleri:** kanal mesajları `messages_channel_ts (channel_id, ts)`, özel mesajlar
  `messages_dm_ts (ts) WHERE dm_id IS NOT NULL` ile bulunur; yalnızca süresi geçmiş satırlar
  okunur.
- **Parça parça:** bir kerede en çok 200 satır silinir (20–40 ms iş) (dosya kaydı, arama girişi, tepki ve
  oylarla birlikte); kilit bırakılır, 3 ms beklenir, sıradaki parçaya geçilir. Diskteki
  dosyalar kilit bırakıldıktan sonra silinir.
- **Zaman bütçesi:** bir geçiş en çok ~2 saniye çalışır; kalan iş bir sonraki dakikaya kalır.
  Büyük bir birikim (ör. saklama süresi ilk açıldığında) birkaç dakikada, sunucuyu
  bekletmeden temizlenir.
- **Nerede kalındığı hatırlanır:** her konuşma için "buraya kadar bakıldı" noktası
  (`App::jobs.retention`). Kalan satırlar (sabitlenmiş mesajlar, yeni yanıtı olan konu kökleri)
  her dakika yeniden okunmaz; yapacak işi olmayan konuşma tek bir dizin sorgusuyla geçilir.
  Bu noktalar saatte bir ve saklama ayarı değişince unutulur (sabitlemesi kaldırılan mesaj ya
  da yanıtları eskiyen konu en geç bir saat sonra silinir).
- Süreli mesajlar `messages_expires` dizininden aynı 200'lük parçalarla silinir; herkese
  `message.deleted` gider.
- Aynı anda yalnızca bir geçiş çalışır (`App::jobs.due`).
- Denetim kaydına temizlik başına bir satır yazılır (`retention.prune`), dakika başına değil.

## 5. Dakika işleri

- `jobs::tick` hiçbir zaman iki kez aynı anda çalışmaz (`JobState` bayrakları); tokio
  zamanlayıcısı geciken dakikaları arka arkaya çalıştırmaz (`MissedTickBehavior::Skip`).
  Aynısı saniyelik oyun saati için.
- Her adım süresini ölçer; **500 ms'yi aşan adım günlüğe uyarı** olarak yazılır
  (`… ms sürdü (sınır 500 ms)`).
- Uzun sürebilecek işler kendi iş parçacığında, üst üste binmeden (`jobs::spawn_guarded`):
  otomatik **yedek**, **Lua betik zamanlayıcıları**. Önceki çalışma sürüyorsa bu tur atlanır.
- **Haber beslemesi** zaten tek seferde bir denetim (`feeds_busy`), her istek 10 sn ile sınırlı.
- **Dizin** kalp atışı saatte bir, üst üste binmez ve en çok 2 dakika sürer.
- Rol ödülleri 10 dakikada bir, toplu sorgularla.

## 6. Kurallar (yeni kod için)

**Veritabanı kilidi altında yapılabilir:** kısa, dizinli sorgular; birkaç yüz satırlık
okuma/yazma; olay gönderme (`hub.send_*` yalnızca kuyruğa koyar).

**Kilit altında yapılmaz:**
- ağ isteği (HTTP, DNS, SMTP), `block_on`;
- dosya okuma/yazma/silme (önce kilidi bırak, sonra dosya);
- resim çözme/küçültme, parola karma, Lua çalıştırma, sıkıştırma;
- üye sayısıyla, mesaj sayısıyla büyüyen döngü içinde satır başına sorgu (N+1). Gerekiyorsa
  önce tek sorguyla topla (`IN (…)`, `JOIN`), ya da işi değişmeyen kısım bir kez olacak şekilde
  kur (bkz. `send_new`);
- bütün tabloyu okuyan sorgu. Yeni bir sorgu yazınca `EXPLAIN QUERY PLAN` ile bak: sık
  çalışan yolda `SCAN messages` olmamalı. Mesaj tablosunda kanal/konu sorgularında dizini
  adıyla iste (`INDEXED BY`), çünkü `thread` gibi çoğu boş sütunlarda SQLite'ın tahmini
  yanılabilir.

**Async iş parçacığında yapılmaz:** yukarıdaki ağır işlerin hepsi ve onlarca milisaniyeyi
geçebilecek her veritabanı işi → `tokio::task::spawn_blocking`. Uzun bir işi parçalara böl,
her parçada kilidi yeniden al.

**Kilidi bırakmak yetmez, kenara çekil:** `std::sync::Mutex` adil değildir; kilidi bırakıp
hemen yeniden alan döngü bekleyenlere sıra vermez. Kilidi döngüde tekrar tekrar alan iş
`jobs::LOCK_SLICE` (5 ms) dolunca kilidi bırakıp `jobs::LOCK_PAUSE` (0,2 ms) uyur
(örnek: `ready_payload`).

**Toplu silme/güncelleme:** 200'lük parçalar, aralarda kilidi bırak ve kısa bekle (3 ms),
zaman bütçesi koy, nerede kaldığını hatırla.

**Dönemsel işler:** `jobs::JobState`'e bir bayrak ekle, `spawn_guarded` ile çalıştır; ağ
bekleyen işe zaman aşımı koy; dakika işinin içinde uzun iş yapma.

**Yayın (fan-out):** kanal olayları `store::readers` ile süzülür (okuma izni olmayan bot
almaz); aynı çerçeve herkese gidiyorsa bir kez kurulur ve `hub.send_users` ile gönderilir.

**Dizin eklemek:** yeni bir şema bloğunda `CREATE INDEX IF NOT EXISTS`; bir tablo `messages`
ya da `users`'a yabancı anahtarla bağlanıyorsa o sütuna dizin koy (yoksa her silmede tablo
taranır).

**Sorgu yazmak (3.2):** istek yolunda `c.prepare_cached(…)` ve `c.query_row_cached(…)`
(`use crate::db::CachedQuery`) kullan; `prepare` / `query_row` yalnızca bir kez çalışan işlerde
(şema yükseltmesi, dışa aktarma, yönetim komutları). Döngüde aynı değeri (konuşmanın adı,
kanal satırı) her satır için yeniden sorma.

**Yayın çerçevesi (3.2):** aynı çerçeve birden çok kişiye gidiyorsa kişi başına `send_user`
döngüsü yerine tek `send_users` çağrısı: çerçeve bir kez kopyalanır ve hub kilidi bir kez alınır.
Kişiye göre değişen alan varsa (ankette kendi oyu, özel konuşmanın adı) yalnızca farklı olanlara
ayrı çerçeve gönder.

**Ölçmek:** değişiklikten önce ve sonra `examples/perf.rs`; yeni bir sıcak yol eklenince
oraya da bir satır ekle.

**Medya iş parçacığı (4.0):** `magnupd-sfu` hiçbir zaman veritabanı kilidini, oda kilidini ya
da bir soketi beklemez. Sunucunun geri kalanının duyması gerekenler (`Note`) `magnupd-voice-ev`
iş parçacığına gider; TCP paketleri bağlantı başına sınırlı kuyruğa (`tcp_writer`), dolunca
düşer. Medya yoluna yeni iş eklerken bu kuralı koru.

---

## 7. Ses ve görüntü (4.0)

Karar: [0053 §B](kararlar/0053-surum-4-0-kapsami.md) · Ayrıntı: [GORUSMELER-4-0.md](GORUSMELER-4-0.md)
· Ölçüm aracı: `crates/magnupd/examples/voice_bench.rs`

Araç sunucuyu aynı süreçte başlatır ve sahte WebRTC katılımcılarıyla (str0m, her biri kendi
iş parçacığında, WebSocket ile giriş yapan) sürer. Her ses paketinde gönderen, sıra numarası ve
gönderildiği an yazılıdır; alıcı tek yönlü gecikmeyi, titreşimi (RFC 3550) ve boşlukları
doğrudan ölçer (aynı saat).

```text
cargo run --release -p magnupd --example voice_bench -- load 20 0 10   # 20 kişi konuşuyor, 10 s
cargo run --release -p magnupd --example voice_bench -- load 4 2 20    # 2'si üç katmanlı kamera da gönderiyor
cargo run --release -p magnupd --example voice_bench -- loss 3 15      # bir gönderenin RTP'sinin %3'ü kayıp
cargo run --release -p magnupd --example voice_bench -- setup 10       # voice.join → ilk duyulan ses
cargo run --release -p magnupd --example voice_bench -- slowtcp 6 60   # 6 UDP + 1 yavaş okuyan ICE-TCP katılımcısı
```

Sonuçlar (2 çekirdek, release; makinede aynı anda başka derlemeler de vardı, bu yüzden
CPU yüzdeleri ±%40 oynar):

| Ölçüm | 3.2 | 4.0 |
|---|---:|---:|
| **Kayıp %3** (bir gönderen): en uzun ses boşluğu | **350 ms** | **100 ms** |
| Kayıp %3: 100 ms'yi aşan boşluk (15 s) | 24 | 1 |
| Kayıp %3: gecikme p99 | 296 ms | 40 ms |
| **Yavaş TCP okuyucu** (6 UDP kişi, 60 s): diğerlerinde en uzun boşluk | **429 ms** | **31 ms** |
| Yavaş TCP okuyucu: 100 ms'yi aşan boşluk / duyulan paket | 36 / 1731 (1800'den) | 0 / 1797 |
| 10 kişi konuşuyor: gecikme p50 / p99 | 2,3 / 4,5 ms | 0,3 / 3,3 ms |
| 20 kişi konuşuyor (19 000 paket/s iletilir): gecikme p50 | 1,6–6,6 ms | 0,5–2,6 ms |
| 20 kişi: medya iş parçacığı CPU | %18–28 | %20–30 |
| 30 kişi (43 500 paket/s): medya iş parçacığı CPU | %52–54 | %44–50 |
| 4 kişi, 2 kamera (simulcast): görüntü | 180 kare/s, 5,0–6,0 Mbps | 180 kare/s, 4,0–5,2 Mbps |
| `voice.join` → ilk duyulan ses (yerel ağ), ortanca | 103 ms | 82 ms |

Okuma:

- **Kayıp:** str0m varsayılan olarak 15 ses paketini sıraya sokmak için bekletiyordu; tek bir
  kayıp paket o kişinin sesini ~300 ms durdurup sonra toplu bırakıyordu. 4.0'da 3 paket (60 ms).
- **Yavaş TCP:** 3.2'de TCP gönderimi tek bir küresel kilit altında engelleyici yazmaydı; okumayan
  bir istemcinin tamponu dolunca medya iş parçacığı her yazmada bekliyor, bütün odalar takılıyordu.
  4.0'da bağlantı başına kuyruk + yazıcı iş parçacığı; dolunca o istemcinin paketleri düşer.
  4.1'de ICE-TCP ve TURN-TCP bağlantılarının okuyucusu ve yazıcısı tokio görevi (iş parçacığı
  değil); kuyruk ve düşürme kuralı aynı.
- **CPU:** paket başına işin çoğu str0m'nin SRTP şifre çözme/şifrelemesi; dizinler ve
  zamanlayıcı yığını (her uyanışta bütün istemciler yerine yalnızca zamanı gelenler ve paket
  alanlar) ölçülebilir bir CPU kazancı getirmedi (gürültü içinde), ama gecikmeyi düşürdü ve
  istemci sayısıyla O(N²) büyümeyi kaldırdı. Tahmini kapasite değişmedi: 2 çekirdekte herkesin
  açık mikrofonla konuştuğu odada 35–45 kişi; DTX ile susanlar saniyede 50 yerine ~2,5 paket
  gönderir, sınır konuşan sayısına bağlı olur.
- **Görüntü:** katman seçimi artık ölçülen bit hızıyla (eskiden sabit tahmin); yerel ağda biraz
  daha temkinli çıkıyor (yükseltme için %15 pay, ölçülen değere RTP başlığı için %5 eklenir).
- **Kurulum:** yerel ağda ağ gecikmesi yok; asıl kazanç gerçek ağda (çalarken hazırlık, erken
  teklif): telefonda ölçülmeli.

## 8. Sunucu programının boyutu (4.0, karar 0053 Ek 2)

Çalışma alanının `[profile.release]` ayarı (`Cargo.toml`): `lto = "fat"`, `codegen-units = 1`,
`strip = true`. Ölçüm: bu makine (2 çekirdek, 7 GB), boş hedef klasöründen
`cargo build --release -j1 -p magnupd` (bağımlılıklar dahil, başka iş yokken), 2026-12-22.

| Ayar | Derleme | Ham dosya | Sembolsüz (`strip`) | Hata ayıklama bilgisi atılmış (`strip --strip-debug`) | gzip -6 (sembolsüz) |
|---|---|---|---|---|---|
| 3.x varsayılanı (LTO yok, 16 birim) | 872 s | 47,0 MB | 36,9 MB | 46,0 MB | 14,8 MB |
| `lto = "thin"`, 1 birim | 854 s | 38,7 MB | 33,0 MB | 38,5 MB | 13,7 MB |
| **`lto = "fat"`, 1 birim (seçilen)** | **809 s** | 36,0 MB | **31,1 MB** | 35,9 MB | **13,3 MB** |

- **Neden fat LTO:** sembolsüz dosya %16 küçüldü (thin: %11); `-j1` ile derleme zaten tek
  iş parçacığında olduğundan süre uzamadı (ölçüm farkı gürültü içinde). Yalnızca `magnupd`
  değişince yeniden bağlama daha uzun sürer; günlük geliştirme `dev` profiliyle olduğu için
  etkilenmez, yalnız paket derlemelerinde hissedilir.
- **Neden `strip = true`:** 3.x paketi (`package-server.sh` içindeki `strip`) zaten tamamen
  sembolsüzdü; artık `target/release/magnupd` da öyle. Hata ayıklama bilgisi yalnız ~1 MB
  (std'ninki); asıl yer tutan semboller (~5–9 MB). Panik iletisi dosya:satır bilgisini
  korur (`panicked at src/x.rs:123`), yalnız `RUST_BACKTRACE` çerçevelerinde işlev adları
  görünmez. Gerekirse `CARGO_PROFILE_RELEASE_STRIP=debuginfo` ile sembollü derlenir.
- **Panik davranışı değişmedi** (`unwind`): Lua betikleri ve arka plan işleri panikleri
  yakalar (`catch_unwind`, `jobs::spawn_guarded`).
- Aynı profil `magnup-ffi`'ye de uygulanır (`build.sh`, `build-android.sh`): `strip` yalnız
  sembol tablosunu siler, FFI işlevleri (`magnup_init`, `magnup_call`, `magnup_poll`,
  `magnup_free`) dinamik sembol tablosunda kalır, Flutter onları bulur. Denendi: Linux
  `cargo build --release -j1 -p magnup-ffi` 143 s, 6,2 MB; Android
  `cargo ndk -t arm64-v8a -P 26 … build --release -j1 -p magnup-ffi` 124 s, 5,5 MB; ikisinde
  de dört işlev `nm -D` ile görünüyor.

## 9. Kötüye kullanım sınırları (4.1)

Giriş yapmamış birinin ya da sıradan bir üyenin sunucuyu yoramaması için konan sınırlar
(hepsi bellekte; IPv6 adresleri /64 olarak sayılır):

| Yer | Sınır |
|---|---|
| Profil resmi (`/api/avatar`, `/api/irc-avatar`) | Çözülen resimler için ortak 192 MiB bütçe (resim başına en az 16 MiB, piksel × 4 bayt); yer açılmazsa 20 sn sonra 503. Kırpma kopyasız (görünüm), büyük resim önce hızlı alan filtresiyle 512'ye, sonra Lanczos3. Üye başına saatte 20. |
| IRC resmi şikâyeti | Adres başına saatte 10, toplam saatte 500, aynı resim için günde 1 kayıt |
| WebSocket (giriş öncesi) | Adres başına 32 bağlantı; `hello` 30 sn içinde, giriş 300 sn içinde |
| Medya UDP → `magnupd-sfu` | Kuyrukta en çok 20 000 paket, fazlası düşer; yeni adresten gelen paket yalnız STUN `USERNAME`'inde adı geçen bağlantıya sorulur (eskiden bütün bağlantılar) |
| ICE-TCP | Adres başına 8 bağlantı, toplam 1000; ilk çerçeve 10 sn içinde ve STUN binding isteği olmalı |
| Medya hatları | Katılımcı başına etiket başına bir hat (ses, ekran sesi, kamera, ekran) |
| TURN | Kullanıcı başına 8, adres başına 64 tahsis (toplam 2000); TCP adres başına 16, tahsis 15 sn içinde; kimliksiz UDP isteklerine adres başına saniyede 20, toplam 2000 yanıt |
| `game.ticket` | Kişi başına 20 canlı bilet, aynı masa için eski bilet döner; liste veritabanı kilidi dışında |
| Dizin | Kayıt anahtarı sunucu başına en yeni 8, her biri tek deneme; `announce` adres başına saatte 30; şikâyet: açık en çok 5000, sunucu başına saatte 50 |
| Katalog | Bekleyen en çok 1000 kayıt; kısa ad tek dizinli sorguyla |
| Lua kalıpları | `^` ile başlamayan kalıpta maliyete başlangıç konumu çarpanı (`len / (tekrar + 1)`), `%1`–`%9` tekrar sayılır |
| `magnup-push` | Adres sınırı önce; jeton tabloları özet (SHA-256) ile, en çok 200 000 kayıt, dolunca 429 |
