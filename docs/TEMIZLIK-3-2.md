# Sürüm 3.2 kod temizliği ve iyileştirme

Tarih: 2026-12-22 · Karar: [0052 §D](kararlar/0052-surum-3-2-kapsami.md) ("gereksiz hiçbir şey
olmasın"; silme onayı 2026-12-22) · Dal: `tur19-temizlik`

Kural: hiçbir özellik kaldırılmadı. Teslim edilmiş istemcilerin (1.x, 2.0.0, 3.0.0, 3.1.0) yeni
sunucuyla çalışması için gerekenler (`inbox.list` / `inbox.read`, eski alan adları, bot API'si),
1.6 veritabanından (şema 18) yükseltme yolu (bütün `if version < N` blokları), SDK'lar
(`sdk/`, `oyun-sdk/`), protokol belgeleri ve lisans dosyaları olduğu gibi kaldı.

1. [Nasıl arandı](#1-nasıl-arandı)
2. [Silinenler](#2-silinenler)
3. [Bağımlılıklar](#3-bağımlılıklar)
4. [Kopya kodun birleştirilmesi](#4-kopya-kodun-birleştirilmesi)
5. [Hız iyileştirmeleri](#5-hız-iyileştirmeleri)
6. [Boyut](#6-boyut)
7. [Bakılıp bırakılanlar](#7-bakılıp-bırakılanlar)
8. [Denetimler](#8-denetimler)

---

## 1. Nasıl arandı

- **Rust, sunucu:** `magnupd` bir kütüphane olduğu için `pub` öğeler derleyicinin "kullanılmıyor"
  uyarısından kaçar. Geçici olarak bütün `pub` öğeler `pub(crate)` yapıldı, `main.rs` kütüphaneye
  modül olarak eklendi ve `cargo check` uyarıları okundu (sonra geri alındı). Çıkan her aday
  testlerde ve `examples/perf.rs`'te ayrıca arandı.
- **Rust, diğer paketler:** `magnup-core`, `magnup-irc`, `magnup-proto`, `magnup-ffi`'nin `pub`
  öğeleri bütün çalışma alanında adıyla arandı.
- **Bağımlılıklar:** `cargo machete` (0.9.1) ve `cargo tree -d`; her bulgu elle doğrulandı.
- **Dart:** `flutter analyze`, hiçbir dosyadan içe aktarılmayan dosyalar, bir kez geçen sınıf,
  işlev, alan, sabit ve getter adları (betikle), `pubspec.yaml` paketlerinin içe aktarılması,
  `assets/` altındaki her dosyanın kodda anılması (oyun seslerinde `game_$key` ile kurulan adlar
  dahil), Kotlin kanal yöntemlerinin Dart'tan çağrılması.
- **Panel:** `web/panel.html` içindeki her JS işlevi ve değişkeninin, her CSS sınıfının
  kullanılması (dinamik kurulan `m1/m2/m3` gibi adlar elle bakıldı).
- **Diğer:** `TODO/FIXME`, yorum satırına alınmış kod, `#[allow(dead_code)]`, `tools/`,
  kök betikler, `site/` dosyaları.

Yorum satırına alınmış kod bloğu, bitmiş TODO ve gereksiz `#[allow(dead_code)]` bulunmadı
(tek `#![allow(dead_code)]` testlerin paylaştığı IRC test sunucusunda, orada gerekli).

## 2. Silinenler

### Sunucu (`crates/magnupd`)

| Öğe | Neden |
|---|---|
| `api::post_from_server` | Hiç çağrılmıyordu; herkes `post_from_server_extra`'yı kullanıyor (belge yorumu ona taşındı) |
| `db::blocked_either` | Hiç çağrılmıyordu (engel denetimi `has_blocked` / `blocked_by` ile); belge yorumu yanlışlıkla `blocked_by`'ın üstünde kalmıştı, o da düzeldi |
| `db::thread_people` | Hiç çağrılmıyordu |
| `jobs::Flag::is_running` | Hiç çağrılmıyordu; bayrak `start()` ile denetleniyor |
| `games::tourney::Game::won_by` | Hiç çağrılmıyordu |
| `mail::Mailer.mode` alanı | Yazılıyor ama hiç okunmuyordu (kip ayarlardan okunuyor) |
| `audit::DEFAULT_DAYS` kullanılmıyordu | Silinmedi: ayarlardaki `audit_days: 90` artık bu sabiti kullanıyor (aynı sayı iki yerde yazılıydı) |

### Panel (`crates/magnupd/web/panel.html`)

| Öğe | Neden |
|---|---|
| CSS `.grid3`, `.kbd`, `.legend` (3 kural), `.on-dot`, `.sk-line`, `.ev-r` | Sayfada hiçbir öğe bu sınıfları kullanmıyor |
| JS `ROLE_TR` | Tanımlanıp hiç okunmuyordu |

### Uygulama (`app/lib`)

| Öğe | Neden |
|---|---|
| `voice_ui.dart` `showVoiceRoomDialog` ve `magnup_ops.dart` `openVoiceRoom` | 0.7'deki "Sesli oda aç" penceresi; kanal listesi yenilenince (kanal oluşturma penceresi) çağrılmaz olmuştu. Sesli oda açmak kanal oluşturma penceresinden yapılıyor |
| `game_cards.dart` `cardRed`, `cardShort` | Hiç çağrılmıyordu |
| `game_kit.dart` `ivoryFace` | Hiç çağrılmıyordu |
| `e2ee.dart` `myDeviceCount` | Hiç çağrılmıyordu |
| `voice.dart` `setPhoneAudio` | Hiç çağrılmıyordu; telefon sesi paylaşım başlatılırken seçiliyor (`shareScreen(withAudio:)`) |
| `nearby.dart` `onConnection` | Hiç çağrılmıyordu; aynı işi beş saniyelik `_tick` yapıyor |
| `brand.dart` `brandCoral` | Hiç kullanılmıyordu |

Silinen dosya, varlık (asset), paket ya da betik yok: hepsi kullanılıyor.

## 3. Bağımlılıklar

| Paket | Nereden | Neden |
|---|---|---|
| `thiserror` | `magnupd` | Sunucuda hiç kullanılmıyordu (çekirdek ve IRC kullanıyor, onlarda kaldı) |
| `serde` | `magnup-push` | Yalnızca `serde_json` kullanılıyor |
| `tracing` | `magnup-core`, `magnup-irc` | Hiç günlük yazılmıyor |
| `base64` (dev) | `magnup-core`, `magnup-ffi` | Normal bağımlılık olarak zaten var |
| `reqwest`, `p256` (dev) | `magnupd` | Normal bağımlılık olarak zaten var (testler onları kullanabiliyor) |
| `tokio-tungstenite` 0.27 → 0.29 | `magnup-core`, `magnupd` (dev) | `axum` 0.29'u kullanıyor; artık tek sürüm. `Cargo.lock`'tan `tokio-tungstenite 0.27`, `tungstenite 0.27` ve `utf-8 0.7` çıktı; kod değişmedi |

`cargo machete` `magnup-core` ve `magnup-ffi`'de `rcgen`, `rustls`, `tokio-rustls`'u kullanılmıyor
sanıyor; bunlar `magnup-irc/tests/common`'daki test IRC sunucusu içindir (`#[path]` ile eklenir).
Bir kez silinip testler derlenmeyince geri kondu; `Cargo.toml`'larda açıklamalı
`[package.metadata.cargo-machete]` istisnası var (`magnupd`'de de `md-5`, kütüphane adı `md5`).
Artık `cargo machete` temiz.

Flutter paketlerinin hepsi kullanılıyor (`media_kit_libs_*`, `unifiedpush_android` içe
aktarılmadan, yerel eklenti olarak çalışır). [UCUNCU-TARAF.md](UCUNCU-TARAF.md) güncellendi
(Rust paketi 517 → 514).

## 4. Kopya kodun birleştirilmesi

- `e2ee.dart`'ın kendi `_rand` / `_randomBytes`'ı yerine `e2ee_protocol.dart`'taki `randomBytes`
  (ikisi de `Random.secure()`).
- `nearby.dart`'ın `_b64url`'ı yerine `e2ee_protocol.dart`'taki `b64url` (aynı gövde).
- Sunucuda `audit_days` varsayılanı tek yerde (`audit::DEFAULT_DAYS`).

## 5. Hız iyileştirmeleri

Ölçüm: `cargo run --release -p magnupd --example perf` (200 000 mesaj, 2 000 kişi, 200 kanal), 2
çekirdek, aynı makine, ortanca değerler. "Önce" 3.2 başlangıcındaki kod (`fa55920`), "sonra" bu
dalın sonu. `perf.rs`'e "2 000 kişi çevrimiçi" satırları eklendi (her üyenin canlı bağlantısı var,
her olay 2 000 kuyruğa girer). Makinede başka işler de çalıştığı için tek sayılar ±%15 oynar;
`ready` için birkaç çalıştırmanın aralığı yazıldı.

| İş | Önce | Sonra |
|---|---:|---:|
| `msg.history` `#genel`, 50 mesaj | 2,9 ms | 0,9 ms |
| `msg.history` sessiz kanal, 50 mesaj | 3,0 ms | 0,9 ms |
| `msg.search` | 3,7 ms | 2,7 ms |
| `channel.list` | 1,1 ms | 0,9 ms |
| `channel.join` `#genel` (2 000 üye) | 18,5–19,9 ms | 7,3–7,8 ms |
| `msg.send` `#genel` | 0,9 ms | 0,6–0,7 ms |
| `msg.send` `#genel`, 2 000 kişi çevrimiçi | 1,6 ms | 1,0–1,1 ms |
| `typing` `#genel` | 0,2 ms | 0,1 ms |
| `typing`, 2 000 kişi çevrimiçi | 0,7 ms | 0,4–0,5 ms |
| `inbox.activity` | 1,8 ms | 0,8 ms |
| `inbox.list` (3.0/3.1 uygulamaları) | 5,3–5,8 ms | 1,7–1,8 ms |
| `inbox.search` | 0,6 ms | 0,5 ms |
| `msg.send @everyone` (2 000 kişilik kutu) | 21 ms | 17–18 ms |
| `ready` (200 kanal, hiç okunmamış) | 223–307 ms (ortanca ~235) | 198–257 ms (ortanca ~205) |
| `ready`, 2 000 kişi çevrimiçi | 230 ms | 197–226 ms |
| Dakika işi, iş yokken | 5,4–5,7 ms | 4,7–5,0 ms |

Sorgu planları (`EXPLAIN QUERY PLAN`) önce ve sonra aynı.

Yapılanlar:

1. **Hazır deyim önbelleği.** rusqlite'ın `query_row` ve `prepare`'i SQL'i her çağrıda yeniden
   derler; önbelleği de 16 deyimdi. İstek yolundaki dosyalarda (`db.rs`'in şema yükseltmesi
   dışındaki kısmı, `perms.rs`, `api.rs`, `api_store.rs`, `api_events.rs`, `api_safety.rs`,
   `api_mod.rs`, `api_inbox.rs`, `api_push.rs`, `api_privacy.rs`) 153 çağrı `prepare_cached` /
   `query_row_cached`'e (`db::CachedQuery`) geçti, önbellek 256 deyim. En büyük kazanç: geçmiş,
   gelen kutusu, kanala katılma (yukarıdaki tablo).
2. **Geçmişte konuşma adı bir kez.** `msg.history` ve `msg.pins` her mesaj için kanalın adını
   ayrı sorguyla (kanal izinlerinin alt sorgularıyla birlikte) alıyordu; artık sayfa başına bir kez
   (`message_proto_in`).
3. **Üye listesi sıralaması.** `db::members` her karşılaştırmada iki adı küçültüyordu (2 000 üyede
   ~40 000 dize); `sort_by_cached_key` ile her ad bir kez. Sıra aynı.
4. **Okunmamış sayımında `lower()` yok.** SQLite'ın `LIKE`'ı ASCII'de büyük/küçük harfi zaten
   ayırmaz, `lower()` da yalnızca ASCII'yi değiştirir; sonuç aynı, her satırın kopyası yok
   (test eklendi: `unread_mentions_ignore_ascii_case`).
5. **Çerçeveler paylaşılır.** `hub` her alıcı bağlantı için çerçevenin ayrı bir kopyasını
   kuyruğa koyuyordu; artık bir kez kopyalanır, bağlantılar aynı baytları paylaşır (`Utf8Bytes`).
   Kuyrukta bekleyen çerçeveler de paylaşılır (yavaş okuyan 2 000 bağlantıda bellek). `send_new`
   kişi başına `send_user` yerine tek `send_users` çağrısı (kilit bir kez).
6. **N+1 sorgular.** Ankette oy verilince 2 000 üyeli kanalda her okuyucu için oy sorgusu ve
   kanal sorgusu yapılıyordu: oylar bir kez okunur, oy vermemiş herkese aynı çerçeve gider.
   Oyun davet kartı her okuyucu için tam `message_proto` (~6 sorgu) kuruyordu: `broadcast_conv`
   ile bir kez. `ready`'de çevrimiçi her tanıdığın adı yeniden sorgulanıyordu: zaten okunan
   satırdan alınır.

`ready`'nin kalan süresinin çoğu okunmamış sayımı: hiç okunmamış her kanalda en yeni 1000 mesajın
satırı okunur (yalnız sayım dizinden ~110 ms, anma için metin de okununca ~135 ms; 200 kanal).
Bkz. [bölüm 7](#7-bakılıp-bırakılanlar).

**Uygulama:** saniyede bir çalışan zamanlayıcı, herhangi bir pencerede "yazıyor" kaydı varsa bütün
uygulamayı yeniden çiziyordu; süresi geçen kayıtlar yalnızca o pencere ekrandayken siliniyordu.
Ekranda olmayan bir pencerede biri yazıp mesaj göndermeden çıkınca uygulama **süresiz olarak
saniyede bir baştan çiziliyordu**. Artık süresi geçen kayıtlar her pencerede silinir; yeniden çizim
yalnızca biri yazarken ve son kayıt düşerken bir kez olur. Görünüş aynı.

## 6. Boyut

| | Önce | Sonra |
|---|---:|---:|
| `magnupd` (release) | 45 257 656 bayt | 44 764 936 bayt (−481 KiB) |
| `magnupd` (release, `strip`; paketteki) | 35 306 120 bayt | 34 870 408 bayt (−425 KiB) |
| Web uygulaması `main.dart.js` | 6 648 483 bayt | 6 648 337 bayt |

Uygulamada silinen Dart kodu zaten derleyicinin ağaç budamasıyla dışarıda kalıyordu; varlık ve
paket silinmediği için Android paketinin boyutu değişmez (ölçülmedi). Çekirdek kütüphanesinden
(`libmagnup_ffi`) `tungstenite 0.27` ve `utf-8` çıktı, ama `magnup-core` WebSocket için zaten tek
`tungstenite` kullanıyordu: sürüm değişti, kopya yoktu.

## 7. Bakılıp bırakılanlar

| Öğe | Neden bırakıldı |
|---|---|
| `api_inbox.rs` `legacy_list`, `inbox.list` / `inbox.read` eski biçimleri | 3.0/3.1 uygulamaları kullanıyor |
| `api_e2ee.rs` `legacy` alanı, e2ee eki eski metin alanı, `extra.system` metni | Eski uygulamalar okuyor (1.6+) |
| `api_store.rs` kapsamsız botlar ("2.0 öncesi botlar her kapsama sahip") | Bot API'si ve eski botlar |
| `db.rs` bütün şema blokları | 1.6'dan yükseltme yolu |
| `#[allow(deprecated)]` (rustls `ring` sağlayıcısı, webauthn `_v2` çağrısı) | Gerekli; açıklamaları yanında |
| `magnup-core` `Manager::history_load`, `Manager::is_running`, `magnup-irc` `Client::is_connected`, `magnup-proto` `nearby::new_id` | Kütüphanelerin açık API'si; yalnızca testler kullanıyor, küçükler |
| `db::open_memory` | Birim testleri kullanıyor |
| `ptt.dart` `setTtl` | Çağrılmıyor: uygulamada telsiz kanalının ses süresi kanal açılırken seçiliyor, sonradan değiştirmek yalnız panelde. Silinmedi; uygulamaya "kanal ayarlarında süre" eklenirse kullanılır |
| `magnup_roles.dart` izin bitleri (`attach`, `mentionAll`) | Protokoldeki izin listesinin aynası |
| Panel `.m1/.m2/.m3` | Sıralama tablosunda `"m" + (i + 1)` ile kuruluyor |
| Yönetim `api_err` / `owner_only` benzerleri (`admin_content.rs`, `admin_privacy.rs`, `admin_store.rs`, `admin_backup.rs`) | Benziyorlar ama durum kodları ve iletileri farklı; birleştirmek davranışı değiştirir |
| Dart `_hm` (`magnup_ops.dart`, `events_ui.dart`) ve `hhmm` (`ui/messages.dart`) | Aynı gövde; çekirdek (`core/`) arayüz dosyasını içe aktarmamalı. Kazanç bir satır |
| RustCrypto'nun iki kuşağı (`digest` 0.10 / 0.11, `sha2`, `hmac`, `p256`, `aes-gcm`, `hkdf`, `rsa` 0.9 / 0.10, `argon2` 0.5 / 0.6) | 0.11 kuşağını `webauthn-rs` 0.6 (`crypto-glue`) getiriyor. Bizim doğrudan bağımlılıklarımızı yükseltmek (sha2 0.11, rsa 0.10, p256 0.14, aes-gcm 0.11, argon2 0.6) büyük sürüm atlaması ve API değişikliği; `lettre` ve `rsa`'yı kullanan e-posta DKIM'i de etkilenir. Ayrı bir iş olarak değer: `cargo tree -d`'deki kopyaların çoğu bu |
| `rand` 0.8 / 0.9 / 0.10 | 0.8'i `rsa` 0.9, 0.10'u `webauthn-rs` getiriyor; 0.9 → 0.10 bizim 40 dosyamızı değiştirir |
| `rcgen` 0.13 / 0.14 | 0.13'ü `rustls-acme` 0.14 getiriyor |
| `thiserror` 1, `base64` 0.21 / 0.23, `nom` 7, `asn1-rs` 0.6 | `rustls-acme`, `webauthn-rs`, `lettre`'nin bağımlılıkları |
| `hashbrown` 0.15, `miniz_oxide` 0.8, `winnow` 0.7 | `rusqlite` 0.37, `png`, `toml` 0.9'un bağımlılıkları; `rusqlite` 0.38 ve `toml` 1.x büyük sürüm |
| `ready`'deki okunmamış sayımı | Satır okumak süresinin çoğu; anma sayısı metin gerektirdiği için kapsayan dizin yardım etmez. Anmaları 3.2'nin gelen kutusu tablolarından saymak, şema 32 öncesi okunmamış mesajlarda sonucu değiştirir; protokoldeki 1000 sınırı da (PROTOCOL §31.2) olduğu gibi |
| Uygulamanın tek `AppScope` (`InheritedNotifier`) yapısı | Her durum değişikliği bütün bağımlı parçaları yeniden çizer (bir karede birleşir). Parçalara bölmek büyük bir yeniden yazım ve arayüzü değiştirme riski; yalnızca açık bir israf (yukarıdaki "yazıyor" zamanlayıcısı) düzeltildi |
| `magnupd` için `[profile.release]` (`lto`, `codegen-units = 1`, `strip`) | Boyutu küçültür ama derleme süresini (2 çekirdekte ~15 dk) uzatır; paketleme betiği zaten `strip` ediyor. Proje sahibine sorulmadan derleme ayarı değiştirilmedi |

## 8. Denetimler

- `cargo test -j1 --workspace`: geçti.
- `cargo clippy -j1 --workspace --all-targets`: uyarı yok.
- `cargo machete`: kullanılmayan bağımlılık yok.
- `flutter analyze` (kullanımdan kalkma bildirimleri dışında): temiz.
- `flutter test`: 94 test geçti.
- `flutter build web --release --no-wasm-dry-run`: derlendi.
- Android/Kotlin ve Flutter paketlerine dokunulmadığı için APK derlenmedi.
