# Tur 19 — Sürüm 3.2.0 (karar 0052)

| İş | Konu | Kim | Durum |
|---|---|---|---|
| A | Gelen kutusu: iki sekme, gruplama, tek tek okundu, kaydırma, sessize alma, arama; `inbox.list` hızı | geliştirici (dal `tur19-inbox`) | Tamam (birleştirildi, şema 32) |
| B | 3.0 kalanları: `ready` yarışı, "Masan bekliyor" hapı, 101 yatay görünüm | geliştirici (dal `tur19-cila`) | Tamam (birleştirildi) |
| C | Bağımsız güvenlik denetimi ve düzeltmeler | geliştirici (dal `tur19-guvenlik`) | Tamam (birleştirildi) |
| D | Kod temizliği ve optimizasyon (A, B, C birleştikten sonra) | geliştirici (dal `tur19-temizlik`) | Tamam (birleştirildi) |
| — | Birleştirme, bağımsız inceleme, 3.2.0 paketleri | ana oturum | Tamam |

D, diğer üç iş birleştikten sonra başlar; silmeler başka dallarla çakışmasın diye.

## Bağımsız inceleme (3.2)

Tarih: 2026-12-22 · Dal: `tur19-inceleme` · Kapsam: `git log 71f6dbc..c1c996f` (3.1.0'dan sonraki
bütün 3.2 değişiklikleri). Kodu yazmamış bir gözden geçirici olarak doğruluk, güvenlik ve hız
açısından okundu; gelen kutusu kodu güvenlik denetiminde incelenmediği için en çok ona bakıldı.

### Bulunanlar ve yapılanlar (önem sırasıyla)

| # | Önem | Bulgu | Yapılan | Test |
|---|---|---|---|---|
| 1 | Orta (güvenlik) | **`X-Forwarded-For`'un ilk değeri alınıyordu.** nginx gibi adresi sona ekleyen bir vekilin arkasında istemci başlığa kendi değerini yazınca o değer "adres" sayılıyordu: her denemede başka bir değer yazarak 3.2'nin adres başına giriş sınırı (15 dakikada 20 yanlış parola), adsız passkey ve IRC profil resmi sınırları aşılabiliyordu. | `util::client_ip` başlığı sağdan okur: yerel / özel olmayan en sağdaki adres (hepsi özelse en sağdaki); birden çok başlık satırı da birleştirilir. Varsayılan kurulumda (vekil yok) ve Caddy örneğinde değişiklik yok. | `util::tests::forwarded_for_is_read_from_the_right`, `review_login_limit_ignores_spoofed_forwarded_for` |
| 2 | Orta (güvenlik) | **Bot kapsamları gelen kutusunu kapsamıyordu.** `messages.read` kapsamı olmayan bir bot `inbox.activity` / `inbox.list` / `inbox.chats` / `inbox.search` ile anıldığı mesajları ve özel mesajları okuyabiliyordu; okuması bazı kanallarla sınırlı bir bot öteki kanallardaki anmaları görüyordu (`inbox.list` için 1.3'ten beri, yeni isteklerle genişledi). | `inbox.*` `messages.read` ister; `read_channels` doluysa `inbox.list`, `inbox.activity`, `inbox.search` kapalı (kapsamsız eski botlar etkilenmez). PROTOCOL §31 tablosu güncellendi. | `review_bot_scopes_cover_the_inbox` |
| 3 | Orta (uygulama) | **Sekme sayıları açılışta hep 0'dı.** `ready` yalnız toplam rozeti taşıyor; Mesajlar / Etkinlik sayıları ilk `inbox.unread` olayına kadar 0 kalıyor, kutu bu yüzden hep Mesajlar sekmesinde açılıyordu. | `ready`'den sonra bir kez `inbox.unread` istenir. | `inbox_sync_test.dart` |
| 4 | Orta (uygulama) | **3.2 uygulaması 3.0/3.1 sunucusunda mesaj kutusunu açamıyordu** ("yüklenemedi"); rozet de `inbox.new` ile artmıyordu (yanıtı gelmeyen `inbox.unread` isteniyordu). Uygulama aynı anda farklı sürümlerde başka sunuculara bağlı olabildiği için olağan bir durum. | Sunucu `ready`'deki `inbox_muted` alanının varlığından tanınır; eski sunucuda kutu `inbox.list` ile dolar, okundu `inbox.read {upto}` ile; gizleme / sessize alma / arama "sunucu 3.2 gerekir" der (kaydırınca satır yerine döner); rozet eskisi gibi artar. | `inbox_sync_test.dart` |
| 5 | Düşük | **Etkinlik sayfası boş gelip `more` diyebiliyordu.** Ayrılınan kanalların ve yalnız engellenen kişilerin grupları sorgudan sonra atlanıyordu; en yeni 30 grup böyleyse sayfa boş, `more: true` geliyordu: uygulama boş sekme gösteriyor, kaydırılamadığı için devamını da istemiyordu (imleç ilerlemediği için aynı sayfayı isteyecekti). | Üyelik ve engel süzgeci sorgunun içinde (`EXISTS`), `limit` yalnız gösterilebilir gruplara uygulanır. | `review_inbox_activity_pages_skip_left_channels_and_blocked_people` |
| 6 | Düşük | **Sessize alınan kanalın önceki okunmamışları rozette kalıyordu** (belge "okunmamış sayısına girmez" diyor); **gizlenen özel konuşma** listede yokken sayılmaya devam ediyordu (satırı olmayan bir "1"). | Etkinlik sayısı sessizdeki kanalları, sohbet sayısı gizlendiğinden beri mesajı olmayan konuşmaları atlar. Gizlenen konuşma yeni mesajla geri gelince yine sayılır. | `review_inbox_counts_leave_out_muted_channels_and_hidden_chats` |
| 7 | Düşük | **`inbox.read` boş listeyle bütün etkinliği okuyordu.** Eski biçim "çözülen listeler boş" diye tanınıyordu: henüz mesajı olmayan bir konuşmayı (`targets: ["@ece"]`) ya da `groups: []` okumak bütün Etkinlik'i okundu yapıyordu. | Eski biçim alanların **yokluğuyla** tanınır (3.0/3.1'in `{}` / `{upto}` istekleri aynı çalışır). | `review_inbox_read_with_empty_lists_reads_nothing_else` |
| 8 | Düşük | **Arama:** engellenen kişinin yazdığı metin bir grubu "eşleşti" yapıyordu (grup onsuz görünse de); `inbox.search` sorgusunun uzunluğu sınırsızdı (FTS ve 2 000 satırlık süzme veritabanı kilidi altında; `msg.search` 200 karakterle sınırlı). | Engellenenlerin satırları eşleşmeye bakılmadan atlanır; sorgu en çok 200 karakter (`bad_request`). | `review_inbox_search_ignores_blocked_and_long_queries` |
| 9 | Düşük | **`ready` bekleme kuyruğu sınırsızdı.** Bağlantı kuyruğu 10 000 çerçeveyle sınırlanmıştı ama `ready` hazırlanırken bekletilen olaylar ayrı bir `Vec`'te sınırsız birikiyordu (ancak `release`'te sınıra takılıyordu). | Bekleyen çerçeveler de `MAX_QUEUED` ile sınırlı: aşılınca bırakılır, bağlantı kapanır (uygulama yeniden bağlanıp tam bir `ready` alır), `release` artık bir şey göndermez. | `hub::tests::held_frames_are_bounded` |
| 10 | Düşük (uygulama) | Başka cihazda okunan özel konuşma (`read.updated`) açık mesaj kutusundaki satırı güncellemiyordu; kutu bir sayfa yüklerken gelen değişiklik (`inbox.changed`) yok sayılıyordu. | `read.updated` özel konuşma içinse kutu yenilenir; yükleme sürerken gelen yenileme yükleme bitince yapılır. | `inbox_sync_test.dart` |
| 11 | Düşük (bakım) | Yükseltmedeki doldurma (`inbox::backfill`) şema 32 bloğunun içinde, bugünkü `MSG_COLS` ile çalışıyordu: ileride `messages`'a sütun ekleyen bir şema 33, 32'den eski veritabanlarının yükseltmesini bozardı. | Doldurma bütün bloklardan sonra çalışır (sonuç aynı; `upgrade_to_32_fills_the_inbox` geçiyor). | mevcut birim testi |

### Bakılıp sorun bulunmayanlar

- **Yetki (gelen kutusu):** `inbox.read` / `inbox.hide` her `UPDATE`'te `user_id = ben`; başkasının
  grup numarası hiçbir şey değiştirmez. `inbox.mute` ve `targets` `resolve` ile (kanalda üyelik,
  özel konuşmada var olan konuşma, yeni konuşma açmaz). Kanaldan ayrılınca / atılınca gruplar
  listede, sayıda, aramada ve eski `inbox.list`'te görünmez (yeniden katılınca geçmiş zaten
  açık). Arama özel mesajlarda yalnız kendi konuşmalarında (`dm_id IN (benim)`). `about`
  yalnızca kendi mesajın (yanıt / dizi kökü kişinin kendi mesajı). Engellenenler sayılardan,
  listeden ve `inbox.new`'den düşüyor.
- **Girdi sınırları:** `limit` kıstırılıyor, `ids` / `targets` en çok 200, `before` / `upto` her
  değerde güvenli (parametreli). 
- **Tetikleyiciler:** yumuşak silme, kalıcı silme (FK `CASCADE` + `inbox_items_gone`), kanal ve
  konuşma silme doğru; `foreign_keys = ON`.
- **Sessize alma ve telefon bildirimi:** `push::on_message` `is_muted` ile atlıyor; uygulamada
  `notifyLevel` "none".
- **3.0/3.1 uygulamaları:** `inbox.list`, `inbox.read {}` / `{upto}`, `inbox.unread` olayının
  `unread` alanı, `inbox.new` aynı.
- **Hub:** `release` / `unbind` / kopma yolları tek kilitte; bekleme `unbind`'da bırakılıyor,
  kopmada bağlantıyla siliniyor; kilitlenme yok (her yol tek `Mutex`, iç içe kilit yok).
  Uygulamada `snapshotLast` yalnız `ready` anındaki son mesaja kadar olanları "sayılmış" sayar;
  sonraki numaralar her zaman büyük olduğu için yanlış eşleşme yok.
- **Güvenlik düzeltmeleri:** rütbe denetimi sıfırlama ve oturum kapatmada; panelde e-posta
  düğmesi yöneticide kapalı (sunucu da 403); kayıt gizleme aramadan önce; SSRF'de bağlantı
  denetlenen adrese; `X-Frame-Options` yalnız HTML'de (dış oyun sayfaları kendi adreslerinden
  geldiği için web uygulamasındaki çerçeve etkilenmez).
- **Temizlik:** hazır deyim önbelleğinde değişken SQL yok (tek istisna `api_purge` sınırlı
  çeşitlilikte); `send_new`, anket oyu ve oyun daveti çerçeveleri önceki kişi başı çerçevelerle
  aynı içerikte; silinen işlevlerin çağrısı kalmamış.
- **Uygulama:** "Masan bekliyor" gözlemcisi, 101 yatay düzen ve "yazıyor" zamanlayıcısı
  (`typingNow` süresi geçenleri sildiği için bir kez daha çizip durur) doğru.

### Düzeltilmeyenler (bilerek)

- **Sessizdeki kanalın eski grupları Etkinlik listesinde kalır** (artık sayılmaz). Karar "yeni
  etkinlik düşmez" diyor; eskileri gizlemek kullanıcının açıkça okumadığı şeyi kaybettirir.
- **Grup başına 50 öğe:** çok kalabalık bir grupta `count` / `unread` 50'de durur (belgede yazılı
  tasarım, PERFORMANS).
- **Arama 2 000 öğeyi kilit altında süzer:** arama hızı sınırlı (saniyede 2), sorgu artık 200
  karakterle sınırlı; ölçülen süre ~0,5 ms.
- **`inbox.mute` `muted` alanı bool değilse** (ör. `"false"` yazısı) sessize alır; istemci
  hatası, protokol `bool` diyor.
- **İki dış vekil zinciri** (CDN + nginx) arkasında adres CDN'inki görünür; böyle kurulumda
  CDN'in gerçek adresi tek başlıkla iletmesi gerekir (GUVENLIK.md).
- **Sürüm numarası** `Cargo.toml`'larda hâlâ 3.1.0 (`magnupd 3.1.0` yazıyor); 3.2.0 paketleri
  hazırlanırken ana oturumda yükseltilmeli.

### Yükseltme denemesi (1.6 veritabanı, şema 18)

`/tmp/stage` (üretim 1.6 kopyası) `/tmp/stage-rev`'e kopyalandı; yollar ve portlar değiştirildi
(HTTP 18095, ses UDP 50993), bu daldan derlenen hata ayıklama `magnupd --config m.toml serve`
çalıştırıldı:

- `pragma user_version` = 32, `pragma integrity_check` = ok; sunucu ~0,5 saniyede dinlemeye başladı.
- WebSocket (`/tmp/smoke32.py`): Deniz / parola123 girişi; girişten sonraki ilk olay `ready`;
  `inbox.activity`, `inbox.chats` (4 konuşma), `inbox.unread` (`{unread: 2, activity: 0,
  chats: 2}`), eski `inbox.list` (5 öğe), `msg.history` (5 mesaj), `inbox.search`,
  `inbox.read {all}` ve eski `inbox.read {}` hepsi başarılı.
- Doldurma yükü: aynı 1.6 veritabanına 40 000 `#genel` mesajı (anma, yanıt, dizi, `@herkes`)
  eklenip yeniden denendi: şema 18 → 32 yükseltmesi ve en yeni 20 000 mesajın doldurulması dahil
  sunucu **0,56 saniyede** (hata ayıklama derlemesi) cevap verdi; 5 142 öğe, 2 492 grup,
  bütünlük denetimi ok, istekler çalıştı. Başlatmayı belirgin bekletmiyor.
- Başlatılan sunucu durduruldu, `/tmp/stage-rev` silindi; `/tmp/stage`'e dokunulmadı (hâlâ şema 18).

### Denetimler

- `cargo test -j1 --workspace`: geçti. `cargo clippy -j1 --workspace --all-targets`: uyarı yok.
- `flutter analyze` (kullanımdan kalkma bildirimleri dışında): temiz. `flutter test`: 97 test
  geçti. `flutter build web --release --no-wasm-dry-run`: derlendi.
