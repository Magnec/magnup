# Mesaj kutusu (gelen kutusu)

Karar: [0043](kararlar/0043-tur-11-kapsami.md) (ilk sürüm, 1.3), [0052 §A](kararlar/0052-surum-3-2-kapsami.md)
(yeniden tasarım, 3.2) · Protokol: [PROTOCOL.md §17](../protokol/PROTOCOL.md) · Sunucu:
`crates/magnupd/src/api_inbox.rs` · Uygulama: `app/lib/ui/inbox_ui.dart`, `app/lib/ui/inbox_format.dart`

3.1'e kadar kutu her anmayı, yanıtı ve özel mesajı ayrı bir kart olarak tek listede
gösteriyordu; bir bildirim yığını gibi duruyordu ve açınca her şey okundu sayılıyordu. 3.2'de
sosyal uygulamalardaki gibi iki sekmeye ayrıldı.

## Kullanıcı için

- **Mesajlar sekmesi:** her özel konuşma tek satır: avatar (çevrimiçi noktasıyla), ad, son
  mesajın ilk satırı (kendi mesajınsa "Sen: …"), saat ve okunmamış sayısı. Dokununca konuşma
  açılır; konuşma görününce okundu olur.
- **Etkinlik sekmesi:** anmalar, mesajlarına yanıtlar ve başlattığın dizilere yanıtlar.
  Aynı kanalda aynı mesaja gelenler tek satırda toplanır:
  - "**Ece** ve 3 kişi seni **#genel**'de andı"
  - "**Kerem** mesajına yanıt verdi" (altında yanıtlanan mesajdan bir satır)
  - "**Ece** dizine 2 kez yanıt yazdı"
  Satırlar gün başlıkları altında durur: **Bugün, Dün, Bu hafta, Daha eski**. Saatler kısa:
  "şimdi", "5 dk", "3 sa", "dün", "Pzt", "12 Mar". Kanal adının eki Türkçe ses uyumuna göre
  seçilir (#genel'de, #oyun'da, #sohbet'te, #oda3'te).
- **Okundu:** kutuyu açmak artık bir şeyi okundu yapmaz. Bir satıra dokununca o satır okunur
  (dizi yanıtında dizi, diğerlerinde mesaj açılır). Sağ üstteki **Tümünü okundu yap**
  (✓✓) açık sekmedeki her şeyi okundu yapar. Okundu bilgisi sunucuda tutulur: telefonda
  okuduğun bilgisayarda da okunmuş görünür, sayılar her cihazda aynıdır.
- **Kaydırma ve düğmeler:** telefonda satırı **sağa kaydır: okundu**, **sola kaydır: gizle**;
  basılı tutunca menü. Bilgisayarda fareyle satırın üstüne gelince **Okundu yap**, **Gizle**
  ve **⋯** düğmeleri çıkar; sağ tık da menüyü açar.
- **Gizle:** etkinlik grubu kutudan kalkar (okunmuş sayılır); aynı yerden yeni bir anma gelirse
  yeni bir satır olarak görünür. Gizlenen özel konuşma bir sonraki mesajla geri gelir.
- **Sessize al:** satırın menüsünden ("#genel sessize al", "Sessize al") ya da sohbetin üst
  menüsündeki **Bildirimler → Sessiz** ile. Sessizdeki kanal ya da konuşma kutuya yeni etkinlik
  düşürmez, okunmamış sayısına girmez, telefona bildirim göndermez, uygulamada da ses ya da
  bildirim çıkarmaz; mesajlar yine gelir. Bütün cihazlarda geçerlidir. Sessizden çıkarmak için
  aynı menü ("Sessizden çıkar") ya da Bildirimler'de başka bir seçenek. Mesajlar sekmesinde
  sessizdeki konuşma üstü çizili zil simgesiyle ve soluk sayıyla görünür.
- **Arama:** üstteki "Kişi ya da mesaj ara" kutusu. Sonuçlar üç bölümde: **Kişiler** (adı
  eşleşen özel konuşmalar), **Özel mesajlar** (metni eşleşen), **Etkinlik** (yazanı ya da
  metni eşleşen gruplar). Türkçe harfler esnek: "sirket" "Şirkette"yi bulur.

## Sunucu tasarımı

### Veri (şema 32)

| Tablo | Ne tutar |
|---|---|
| `inbox_items (user_id, message_id, grp, read)` | Kişi başına bir etkinlik öğesi; mesaj gönderilirken yazılır |
| `inbox_groups (user_id, grp, kind, channel_id, ref, last_id, hidden)` | Gruplar; `grp` grubun ilk mesajının numarası, `ref` yanıtlanan mesaj / dizi kökü (anmada 0), `last_id` en yeni öğe |
| `inbox_prefs (user_id, conv, muted, hidden_upto)` | Konuşma başına sessize alma ve gizleme (`conv`: `c:<kanal>` / `d:<özel>`) |

Özel konuşmalar için ayrıca öğe yazılmaz: Mesajlar sekmesi `dms` tablosundan ve konuşmanın
kendi okundu işaretinden (`reads`) kurulur. Böylece konuşmayı okumak kutudaki satırı da okur,
iki ayrı okundu durumu olmaz.

**Gruplama:** yeni öğe, aynı kişi + aynı tür + aynı kanal + aynı hedef mesaj için en yeni
gizlenmemiş grubun en yeni öğesi **24 saatten** yeni ise o gruba girer; değilse yeni grup
başlar. Böylece bir grup sonsuza dek büyümez ve gün başlıkları anlamlı kalır.

**Türün önceliği:** bir mesaj hem yanıt hem anma olabilir; tek öğe yazılır: yanıt > dizi > anma.

**Silinme:** tetikleyiciler (`inbox_items_gone`, `inbox_message_deleted`, `inbox_prefs_channel`,
`inbox_prefs_dm`) mesaj silinince (yumuşak ya da kalıcı: saklama süresi, toplu silme, kanal
silme, hesap silme) öğeyi, öğesi kalmayan grubu ve silinen konuşmanın tercihlerini kaldırır.
Silme yollarının hepsine kod eklemek gerekmez.

### Hız (docs/PERFORMANS.md)

3.1'deki `inbox.list` her açılışta katıldığın bütün kanalların mesajlarını `LIKE` ile
tarıyordu (en yeni 20 000 mesajla sınırlı olsa da kilit altında). Şimdi:

- **Yazarken:** metinde `@` yoksa ad sorgusu yapılmaz; adlar metinden ayrıştırılıp dizinle
  (`users.uname`) bulunur; sessize alanlar ve yazarı engelleyenler tek sorguyla. Bir
  `@everyone` 2 000 üyeli kanalda tek savepoint içinde 2 000 satır yazar.
- **Okurken:** gruplar `inbox_groups_list (user_id, hidden, last_id)` dizininden imleçle
  (`before` = önceki sayfanın son `last` değeri) sayfa sayfa; grubun kişileri
  `inbox_items_grp` dizininden en çok 50 öğe; okunmamış sayısı kısmi dizin
  `inbox_items_unread` üzerinden en çok 99 satır.
- **Mesajlar sekmesi:** her özel konuşmanın son mesajı `messages_dm` dizininden tek satır;
  yalnızca sayfadaki konuşmaların okunmamış sayısı hesaplanır.
- **Arama:** özel mesajlarda tam metin dizini (FTS5, en yeniden başlar ve 20'de durur);
  etkinlikte kişinin en yeni 2 000 öğesi (dizinden) bellekte süzülür.

Ölçüm: `cargo run --release -p magnupd --example perf` kutu isteklerini ve `@everyone`
gönderimini de ölçer; sorgu planları `plan inbox …` satırlarında.

### Eski uygulamalar

3.0 ve 3.1 uygulamaları `inbox.list`, `inbox.read` ister ve `inbox.new`, `inbox.unread`
olaylarını dinler; hepsi çalışır:

- `inbox.list` etkinlik öğelerini ve karşı tarafın özel mesajlarını eskisi gibi tek tek,
  yeniden eskiye verir; `read` saklanan durumdan ve konuşmanın okundu işaretinden gelir.
- `inbox.read {}` (eski uygulama kutuyu açınca gönderir) etkinliği okundu yapar; **özel
  konuşmalara dokunmaz** (yoksa eski bir bilgisayarda kutuyu açmak telefondaki okunmamış özel
  mesajları silerdi). Eski uygulamanın rozeti bu yüzden okunmamış özel konuşma varken sıfıra
  inmez; konuşma okununca iner.
- `unread` artık "okunmamış etkinlik + okunmamış özel konuşma sayısı"dır (en çok 99).

### Sayılar neyi saymaz (bağımsız inceleme, 3.2)

Okunmamış etkinlik sayısına sessizdeki kanalların ve ayrıldığın kanalların öğeleri, engellediğin
kişilerin mesajları girmez (sessize almadan önce gelmiş olanlar da). Okunmamış sohbet sayısına
sessizdeki, engellediğin kişiyle olan ve **gizlediğin** konuşmalar girmez; gizlenen konuşma yeni
bir mesajla geri gelince yeniden sayılır (satırında bütün okunmamışları görünür). Kısaca: sayı,
listede görünen satırların sayısıdır.

`inbox.activity` sayfaları ayrıldığın kanalların ve yalnız engellediğin kişilerden oluşan
grupları sorgunun içinde atlar; böyle gruplardan oluşan bir sayfa boş gelip `more` demez.

### Eski sunucular (3.2 uygulaması, 3.0/3.1 sunucusu)

Uygulama sunucunun sürümünü `ready`'den anlar (`inbox_muted` yoksa eski sunucu). Eski sunucuda
kutu `inbox.list` ile dolar: Etkinlik'te her öğe ayrı satır, Mesajlar'da karşı tarafın son özel
mesajları kişi başına bir satır; okundu `inbox.read {upto}` ile (eski işaret). Gizleme, sessize
alma ve arama yoktur (dokununca "sunucu 3.2 gerekir" yazar); rozet eski uygulamalardaki gibi her
`inbox.new` ile bir artar.

### Bot anahtarları

`inbox.*` bot anahtarında `messages.read` kapsamı ister; okuma yalnız bazı kanallarla
sınırlıysa `inbox.list`, `inbox.activity` ve `inbox.search` kapalıdır (öteki kanallardaki
anmaları gösterirlerdi).

### Yükseltme

Şema 32'ye geçişte sunucunun en yeni 20 000 kanal mesajından etkinlik öğeleri yazılır
(adıyla anmalar, yanıtlar, dizi yanıtları; izin hesabı gerektiren `@everyone` hariç). Eski
`users.inbox_read` işaretine kadar olanlar okunmuş başlar. `users.inbox_read` sütunu yalnızca
bu geçiş için kalır.

## Uygulama

- `inbox_ui.dart`: iki sekme (sayılarıyla), arama kutusu, Tümünü okundu yap, sonsuz kaydırma
  (sona 300 piksel kala sonraki sayfa), aşağı çekip yenileme. Telefon genişliğinde (< 600)
  kaydırma, daha genişte fareyle üzerine gelince düğmeler. Renkler temadan (`MagnupColors`),
  avatarlar `NickAvatar`.
- `inbox_format.dart`: gün başlıkları, kısa saatler, grup başlıkları ve Türkçe ek; testleri
  `app/test/inbox_format_test.dart`.
- Sessize alma: `AccountSession.inboxMuted`; `notifyLevel` sessizdeki konuşma için `none`
  döner, Magnup sunucusunda **Bildirimler → Sessiz** sunucuda sessize alır, başka seçenek
  sessizden çıkarır.
- Sayılar: `inbox.new` gelince 0,4 saniye sonra `inbox.unread` istenir (art arda gelenler
  tek istek); başka cihazdaki okuma `inbox.unread` ve `inbox.changed` ile gelir.

## Açık konular

- Düzenlenen bir mesaja sonradan eklenen `@ad` kutuya düşmez (yalnız gönderim anı).
- Gruplama penceresi (24 saat) sabit; gerekirse ayar yapılabilir.
