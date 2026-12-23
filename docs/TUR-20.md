# Tur 20 — Sürüm 4.0.0 (karar 0053)

| İş | Konu | Kim | Durum |
|---|---|---|---|
| S | Görüşmeler, sunucu: TCP kuyruğu, konuşuyor olayı, sıralama beklemesi, DTX, sıcak yol, ses öncelikli, kopunca sürme, çalarken hazırlık, arama bildirimi (sunucu ve push), ölçüm düzeneği | geliştirici (dal `tur20-ses-sunucu`) | Tamam (birleştirildi) |
| İ | Görüşmeler, uygulama: hızlı açılış, sinyal sırası, sessizde gönderim yok, yeniden bağlanma, Android ses yönlendirme ve yakınlık sensörü, Android simulcast, arka planda kamera, tam ekran gelen arama | geliştirici (dal `tur20-ses-istemci`) | Tamam (birleştirildi) |
| D1 | Çok dil, sunucu ve panel: `locale`, çeviri yükleyici, İngilizce komutlar, sunucu metinleri anahtara, panel `t()`, İngilizce | geliştirici (dal `tur20-dil-sunucu`) | Tamam (birleştirildi, şema 33) |
| D2 | Çok dil, uygulama: gen-l10n, istemci komutları, bütün arayüz metinleri ARB, İngilizce, dil ayarı, sağdan sola | geliştirici (dal `tur20-dil-uygulama`) | Tamam (birleştirildi) |
| D3 | Son geçiş: görüşme metinleri, mağaza botları İngilizce, kalan sunucu metinleri, çekirdekte `locale`, telsiz süresi uygulamada, küçük derleme, i18n-check birleşimi | geliştirici (dal `tur20-son`) | Tamam (birleştirilmeyi bekliyor, şema 34) |
| — | Birleştirme, bağımsız inceleme, 4.0.0 paketleri | ana oturum | Tamam (inceleme birleştirildi, 4.0.0 paketlendi) |

Görüşmelerin ortak protokol sözleşmesi aşağıda; iki geliştirici buna göre çalışır, birleştirmede
ana oturum uzlaştırır.

## Protokol sözleşmesi (görüşmeler, 4.0)

- `voice.layers`: her iz için yeni düzey `"off"`: sunucu o izi o izleyiciye iletmez, bütçeye
  saymaz. Uygulama görünmeyen kutular ve arka plan için gönderir.
- Yeni olay `voice.speaking {room, user, on}`: yalnızca odadakilere. "Konuşuyor" değişikliği
  artık `voice.state` ile kanalın bütün üyelerine gitmez (`voice.state` katılma/ayrılma/medya
  değişikliğinde sürer). Eski uygulamalar için odadaki eski istemcilere uyumluluk sunucunun işi.
- Bire bir arama: arayan çalarken `call:<id>` odasına katılıp bağlantısını kurabilir; arama
  `active` olana kadar medya iletilmez. Aranan mikrofonu kabulden önce açmaz.
- Kopma: WebSocket kapanınca katılımcı ve arama 30 s tutulur. Aynı oturumla yeniden giriş
  yapan bağlantı `voice.resume {room}` gönderir (ya da sunucu `ready` içinde süren odayı
  bildirir: `voice_active {room, call_id?}`); uygulama tam bir `voice.offer` ile ICE'yi yeniden
  kurar. 30 s içinde dönmezse eskisi gibi çıkarılır.
- Arama bildirimi: `call.start` artık arananın çevrimiçi olmasını şart koşmaz. Aranının canlı
  bağlantısı yoksa (ya da yalnız arka planda telefonu varsa) sunucu yüksek öncelikli bir push
  gönderir: `{"type":"call","call_id","from","from_name","video","server"}`; iptal ya da
  başka cihazda yanıtlanınca `{"type":"call_end","call_id"}`. Çalma süresi 45 s. Push FCM
  (veri mesajı, yüksek öncelik) ve UnifiedPush ile gider. Uygulama push'tan açılınca bağlanıp
  `call.accept` / `call.decline` gönderir.
- Ayrıntılar PROTOCOL §10.3'e (yeni bölüm) sunucu geliştiricisi tarafından yazılır.

## Protokol sözleşmesi (çok dil, 4.0)

- `hello` ve `auth` isteğinde isteğe bağlı `locale` (BCP 47: `tr`, `en`, `de`, `az`, `ar`, `ru`,
  `uk`, `fa`). Yoksa hesabın `locale` değeri, o da yoksa sunucu varsayılanı (`tr`).
- `account.update {locale}` hesabın dilini değiştirir ve o bağlantının dilini de; `ready.user`
  ve `account.updated` içinde `locale` döner.
- Sunucunun kullanıcıya giden bütün metinleri bağlantının dilinde gelir (hata `msg`, sistem
  satırı `text`, `command.list` açıklamaları, `/help`). Hata nesnesine `key` ve `args` eklenir.
- Komut adları ve seçenek adları `docs/COK-DIL.md` §3'teki İngilizce adlardır (`/clear`,
  `/leave`); Türkçe adlar kaldırılır.

## Bağımsız inceleme (4.0)

Dal `tur20-inceleme` (taban `782257d`, birleştirilmiş 4.0). İnceleyen kodu yazmadı; dört dalın
birleşme yerlerine (görüşmeler sunucu ↔ uygulama ↔ Android, çok dil sunucu ↔ panel ↔ uygulama)
özellikle bakıldı.

### Bulunan ve düzeltilenler

| Önem | Ne | Düzeltme |
|---|---|---|
| Yüksek | **Bir karakter kanal geçmişini bozuyordu.** Sunucu ertelenmiş metinleri U+FDD0…FDD2 işaretleriyle taşıyor; çerçeveyi kuran `i18n::render_frame` kapanmayan bir U+FDD0 görünce çerçevenin **geri kalanını atıyordu** (geçersiz JSON). WebSocket ve web kancası girdileri temizleniyordu ama HTTP ile gelenler temizlenmiyordu: herhangi bir üye adında U+FDD0 olan bir dosya yükleyip paylaşınca o mesajı taşıyan her çerçeve (canlı mesaj, `msg.history`) herkes için bozuluyordu; RSS başlığı, radyo şarkı adı, dizin kaydı ve katalog girdisi de aynı yoldan. | `render_frame`/`render_text`: işaret oluşturmayan karakter (kapanmayan, tek bir JSON metnine sığmayan) yalnızca atılır, çerçevenin geri kalanı ve gerçek ertelenmiş metinler korunur. Ayrıca girişte temizlik: dosya adları (`clean_filename`), `/api/` altındaki bütün JSON ve düz metin istek gövdeleri (`http_layer`; yüklenen dosyalar hariç), besleme ve Lua `http` gövdeleri (`fetch_text_hosts`), radyo "şimdi çalıyor", dizin ve katalog cevapları. Testler: `i18n::tests::stray_markers_keep_frames_valid`, `server.rs::http_inputs_carry_no_text_markers`. |
| Orta | **Uzun sunucu adında telefon çalmıyordu.** Ağ geçidi (`magnup-push`) 200 bayttan uzun değerli arama mesajını 400 ile reddediyor; sunucu adı 60 karakter (60 emoji = 240 bayt) olabildiği için arama bildirimi hiç gitmiyordu. | `api_push::call_ring` değerleri karakter sınırında 200 bayta kısaltır. Test: `voice.rs::call_push_values_fit_the_gateway_and_one_device_answers`. |
| Orta | **Aynı aramayı iki cihaz aynı anda yanıtlayabiliyordu:** `call.accept` aramayı kopyalayıp denetliyor, sonra ayrı bir kilitle `answered` yazıyordu; iki iş parçacığında ikisi de başarılı olabilirdi. | Denetim ve yazma tek kilit altında. (Yarış testle tekrarlanamaz; test ikinci cihazın `conflict` aldığını doğrular.) |
| Orta | **Panel, İngilizcede hataları yeşil "başarılı" gösteriyordu:** `toast()` türü verilmeyince iletide Türkçe hata sözcükleri arıyordu; sekiz yerde hata türsüz gönderiliyordu. | Hata bildirimleri açıkça `"bad"`; tahmine İngilizce sözcükler de eklendi. |
| Düşük | İngilizce panelde kalan Türkçe sözcükler: "davetle", "reddedildi", "iptal", "kopyala", "bekliyor", "harf", "Otomatik (Let's Encrypt)", kurulumda kullanıcı adı/parola ipuçları, "Harici servis"; yinelenen etkinlik aralığı Türkçe söz dizimiyle kuruluyordu ("3 days every"). | Yeni anahtarlar (`events.every_n`, `events.interval_label` ICU `select` ile; `common.status_*`, `setup.*_hint`, `settings.tls_auto`, `games.unit_letters`, `games.waiting_lc`); kullanılmayan 4 anahtar silindi. |
| Düşük | Eski `/kalıp` adı Türkçe panel metinlerinde, PROTOCOL §, TOPLULUK, PANEL belgelerinde; site komut listesinde `/zar`, `/anket`, `/oyun`…; Lua belgesi örneği `/zar`; kod yorumlarında `/duyuru`, `/yasakla`, `/yardım`. | `/snippet`, `/dice`… ile değiştirildi. |
| Düşük | `hub::send_conns` (oda içi ses olayları, `call.ringing` girişte) çerçeveyi dile göre kurmuyordu (bugün işaretli metin taşımıyor ama tuzak). `send_conn` büyük cevapları herkesin paylaştığı hub kilidi altında kuruyordu. `langs_of` yalnız yan yana tekrarları siliyordu. | `send_conns` `Frames` ile; `send_conn` işaretli çerçeveyi kilit dışında kurar; `langs_of` sıralayıp siler. Test: `hub::tests::send_conns_render`. |
| Düşük | Besleme hatası "10 saniyede cevap gelmedi." koda gömülü Türkçe. | `store.feed.timeout`. |

### Düzeltilmeyenler (gerekçeyle)

- **Sürüm hâlâ 3.2.0** (`Cargo.toml`, `pubspec.yaml`). Uygulama `voice.layers` "off" düzeyini
  yalnızca sunucu sürümü ≥ 4 ise gönderir; 4.0.0 paketlenirken sürüm yükseltilmeli (ana oturumun işi).
- **İletilen sistem satırı** (`msg.send {forward}`) kaynağın `text` sütununu (Türkçe) kopyalar;
  İngilizce okuyan iletilen arama kaydını Türkçe görür. Nadir; `extra.i18n` kopyalanarak çözülebilir.
- **Android bildirim kimliği** yalnız `call_id`'den: iki ayrı sunucudan aynı numaralı arama aynı
  bildirimi paylaşır (ve `call_end` ötekini kapatabilir). Çok sunuculu ve eşzamanlı aramada nadir.
- Panelde gösterilen bazı sunucu hataları hâlâ Türkçe `format!` metni: `mail.rs` ("e-posta kapalı",
  "geçersiz adres"), `admin_backup.rs` ("yedek alınamadı"). Bilerek bırakılan CLI/günlük metinleri
  gibi değil; sonraki turda anahtara taşınmalı.
- `error.bad_frame` ayrıştırma hatası istemcinin gönderdiği metni içerebilir; artık işaretler
  çerçeveyi bozamadığı için yalnızca gönderen kendine katalogdaki bir metni gösterebilir (zararsız).
- `http_layer` `/api/` JSON cevaplarını (en çok 32 MiB) belleğe alıp kurar; bugünkü cevaplar küçük.
- Android tarafı yalnızca kod okumasıyla incelendi (FCM alıcısı `c2dm.permission.SEND` korumalı,
  CallStyle için tam ekran amaç var, yedek düz bildirim var, `inFront` doğru güncelleniyor);
  `docs/GORUSMELER-UYGULAMA-4-0.md` cihaz listesi geçerli.

### Uçtan uca uyuşma (doğrulandı)

`caps: ["queue"]` (join ve resume), `trickle: false` (join ve resume cevabı), `voice.resume` yalnızca
aynı oturum (başka oturum `not_found`, test var), `ready.voice_active {room, call_id?}`,
`voice.speaking {room, user, on}` (uygulama okuyor), "off" sürüm ≥ 4 denetimi, push yükü (bütün
değerler metin; Kotlin `FIELDS` ve Dart `CallPush.fromMap` aynı alanlar), `server` eşleşmesi
(`https://`, sondaki `/`, büyük/küçük harf; tek hesapta yedek), çalma 45 s her iki tarafta,
`call_end` ve `answered_elsewhere` hem push hem WebSocket yolundan.

### Panel çalışma denetimi

`/tmp/panelcheck` (jsdom): panel gerçek sunucudan (aşağıdaki yükseltme kopyası) yüklendi, 29
sayfa ve 7 oyun sekmesi hem Türkçe hem İngilizce açıldı; her sayfada tehlikesiz düğmeler,
sekmeler ve satırlar sırayla tıklandı (toplam 378 tıklama; açılan pencere ve çekmeceler kaydetmeden kapatılarak).
Çalışma hatası, işlenmemiş söz (promise) reddi, ekranda çıplak anahtar ya da
`undefined`/`NaN` yok. (jsdom'da olmayan `structuredClone` ve `HTMLMediaElement.play` taklit edildi.)

### Yükseltme denetimi

`/tmp/stage` (şema 18, üretimdeki 1.6) `/tmp/stage-rev4`'e kopyalandı (HTTP 18096, UDP 50992,
TURN 34992). Yeni `magnupd` açılışta şemayı **34**'e taşıdı, `integrity_check` ok. WebSocket
(`/tmp/smoke40.py`, Deniz, `locale` en ve tr): `command.list` 21 İngilizce ad, açıklamalar
dilde ("Roll a die" / "Zar at"); `/dice` çalıştı (sistem satırı dilde); `zar` → `unknown_command`
dilde; `inbox.unread`, `msg.history`, `account.update {locale}` tamam; `voice.join` cevabında
`trickle: false`; çevrimdışı ve telefonsuz kişiye `call.start` → `not_found` (`error.not_online`).
Panel `/dashboard`, `/setup`, `/panel` tr ve en 200, `<html lang dir>` doğru. Kopya silindi.

### Denetimler

`cargo test -j1 --workspace` geçti; `cargo clippy -j1 --workspace --all-targets` temiz;
`python3 tools/i18n-check.py` ok; `flutter analyze` (kullanımdan kalkanlar dışında) boş;
`flutter test` geçti; `flutter build web` derlendi (Dart koduna dokunulmadı, APK derlenmedi).
