# 0043 — Tur 11: kalan özellikler (1.3.0)

Tarih: 2026-12-19 · Durum: Kabul edildi (proje sahibi seçti)

Proje sahibinin sözü: "kalan özellikleride eklemeye başlayalım". Seçimler AskUserQuestion ile yapıldı; hepsi tek sürümde (1.3.0) teslim edilecek.

## Topluluk

| Özellik | Karar |
|---|---|
| Etkinlikler | Sunucuda tarihli etkinlik: başlık, açıklama, başlangıç/bitiş, isteğe bağlı sesli oda ya da kanal. Katılıyorum / Belki / Katılmıyorum. Başlamadan önce katılanlara hatırlatma bildirimi. |
| Mesaj kutusu | Beni anan, yanıtlayan mesajlar ve özel mesajlar bütün kanallardan tek listede; okundu işaretleme. |
| Ana sayfa | Sunucu özeti: aktif sesli odalar (kimler var), yaklaşan etkinlikler, son duyurular, çevrimiçi kişiler. |
| Radyo | Sunucu yöneticisi canlı yayın adresleri ekler (ör. AzuraCast); herkes uygulamada dinler, şu an çalan bilgisi gösterilir. |
| Üye listesi filtreleri | Çevrimiçi / role göre / ada göre süzme. |
| Kurallar ve duyurular | Menüden sunucu kuralları sayfası ve salt okunur (duyuru) kanallar tek dokunuşla. |
| Görüntülü Odalar sekmesi | Kaldırılır: kamera sesli odalarda var. |

## Oyunlar

Proje sahibinin sözü: "Oyun kısmını cok iyi dusunmemiz gerekiyor. Mini oyunların yanı sıra Tavla, stranç, okey karsılıklı oynanabilsin. Başkalarıda magnup için oyun geliştirebilsin gerekli api sağlayalım ve dokumanda anlatalım".

| Konu | Karar |
|---|---|
| Mimari | **Hakem sunucuda.** Yerleşik oyunların kuralları, sırası ve gizli bilgisi (okey taşları, zar) `magnupd`'de; istemci yalnızca ekranı çizer ve hamle önerir. Sunucu her hamleyi denetler. |
| Yerleşik oyunlar | Tavla, Satranç, Okey (4 kişi), XOX, Taş-kağıt-makas, Zar, Bilgi yarışması. |
| Dış geliştiriciler | Oyunun ekranı bir web sayfası (uygulama içinde açılır), kuralları geliştiricinin kendi sunucusunda (oyun botu). Magnup Oyun API'si (bot jetonu ile, protokol üzerinden) ve tarayıcı tarafı JS SDK'sı; belgelerde anlatılır. |
| Nerede | Kanalda davet kartıyla (izleyici olunabilir), özel mesajda, sesli odada (masa), Oyunlar sekmesinde lobi (açık masalar, hızlı eşleşme, skor tablosu). |

## Altyapı ve güvenlik

| Konu | Karar |
|---|---|
| Zayıf bağlantıda kalite | Meet gibi: kamera ve ekran birkaç kalitede (simulcast) gönderilir; sunucu her izleyiciye bağlantısına uygun katmanı iletir. |
| IRC'de avatar paylaşımı | IRC ağlarında iki Magnup kullanıcısı birbirinin profil resmini görür. Resimler **chat.magnup.com**'da (resmi sunucu) durur; IRC'de yalnızca kısa kimlik paylaşılır (karar: SUNUCUYA-ERTELENENLER.md'deki tasarım). |
| Özel mesajlarda uçtan uca şifreleme | **Her özel mesajda açık** (iki taraf da 1.3+ ise kendiliğinden). Sunucu içeriği okuyamaz. |
| Yeni cihaz | **Kurtarma anahtarıyla:** kullanıcı bir kurtarma şifresi belirler; yeni cihazda girerse eski şifreli mesajlar da açılır. Unutursa eskiler okunamaz. |
| Yerel geçmiş | Masaüstündeki IRC geçmişi dosyası şifreli saklanır (anahtar işletim sisteminin anahtarlığında). |
| Teslim | Hepsi tek sürümde: 1.3.0. |

## Uygulanış notları (1.3.0)

- Oyun yerlerinin dördü de yapıldı; lobideki "hızlı eşleşme" kart başına **Hızlı oyna** düğmesi.
- Uçtan uca şifreleme 1.3.0'da özel mesaj **metnini** (ve düzenlemeleri) kapsar; dosyalar,
  resimler ve sesli mesajlar şifrelenmez. Algoritmalar ve sınırlar: [SIFRELEME.md](../SIFRELEME.md).
  Kurtarma şifresi en az 10 karakter.
- Simulcast masaüstü ve web göndericide açık; Android göndericide kapalı.
- IRC avatar deposu sunucu ayarıyla açılır (`irc_avatars`, varsayılan kapalı); chat.magnup.com'da
  yönetim panelinden açılacak.
- Yerel geçmiş şifrelemesi anahtarlık yoksa devreye girmez (SQLCipher yerine satır düzeyinde AES-GCM).
