# Tur 4 (0.6.0): Cilalama

İlgili kararlar: [0029](kararlar/0029-gorsel-dil-ve-sadelik.md), [0030](kararlar/0030-hizli-gecis-sessize-alma-kaydedilenler.md)

## Kapsam (proje sahibinin seçtikleri)
1. Görsel cilalama: yazı tipi seçimi, mercan vurgu, "Yakında" öğelerinin gizlenmesi, tutarlı diyaloglar/menüler, iki bölmeli Ayarlar, boş durum ekranları
2. Ctrl+K hızlı geçiş
3. Sessize alma ve rahatsız etme
4. Kaydedilen mesajlar, taslaklar, markdown biçimlendirme (`**kalın**` vb.)

## İlerleme (0.6.0)

| # | Özellik | Durum | Not |
|---|---|---|---|
| 1 | Yazı tipi seçimi | ✅ | Manrope (varsayılan), Inter, Roboto; klasik görünümde JetBrains Mono. Gömülü, OFL lisanslı, Hakkında → lisanslar |
| 1 | Mercan vurgu | ✅ | Gece temasında. Seçili öğeler dolgu yerine hafif mercan tonu |
| 1 | "Yakında" gizleme | ✅ | Varsayılan gizli; Ayarlar → Görünüm → Diğer'den açılır |
| 1 | Görsel cilalama | ✅ | Yeni sol şerit (her sunucu ayrı simge, okunmamış/seslenme rozeti, bağlantı durumu), sade sohbet başlığı, iki bölmeli Ayarlar (Profil, Görünüm, Bildirimler, Sohbet, Gizlilik ve veriler, Hakkında), yuvarlatılmış diyalog/menü/düğme/giriş alanları, yüzen bildirim şeritleri, ince kaydırma çubukları, yeni boş ana sayfa |
| 2 | Ctrl+K hızlı geçiş | ✅ | Seslenmeli pencereler ve son açılanlar üstte; ↑↓ Enter Esc. Sol şeritte büyüteç düğmesi |
| 3 | Sessize alma | ✅ | Başlıktaki ⋮ menüsü: Tüm mesajlar / Sadece seslenme / Sessiz. Listede zil-üstü-çizili simge, gri rozet |
| 3 | Rahatsız etme | ✅ | Durum menüsü ve Ayarlar → Bildirimler. Avatarda kırmızı eksi |
| 4 | Kaydedilenler | ✅ | Mesaj üzerindeki yer imi düğmesi; sol şeritte yer imi simgesi ve sayısı; arama; tıklayınca pencereye gider |
| 4 | Taslaklar | ✅ | Pencere değişince ve uygulama kapanınca korunur; listede kalem simgesi |
| 4 | Biçimlendirme | ✅ | `**kalın**`, `*italik*`/`_italik_`, `~~çizili~~`, `` `kod` `` (yumuşak arka planlı sabit genişlik), `||spoiler||` (tıklayınca açılır). Ayarlar → Sohbet'ten kapatılabilir |

### Düzeltmeler
- "No Overlay widget found" (bildirim baloncuğu ipucu) giderildi.
- Bu turda yazı tipi değişikliği sırasında bozulan sabit genişlik (`monospace`) alanı yakalanıp düzeltildi; testle korunuyor.

### Doğrulama
- `cargo test`, `flutter test` (markdown, satır içi kod, mesaj metni), `flutter analyze` temiz.
- Ekran görüntüleriyle denendi: ana ekran, Ctrl+K, durum menüsü, Ayarlar'ın bölümleri, yazı tipi seçimi, kaydedilenler, biçimlendirilmiş mesaj ve spoiler.

## 0.6.1: Kapatılan pencereler ve çıkılan kanallar geri geliyordu
**Belirti (proje sahibi):** Uygulamayı kapatıp açınca kapattığı konuşmalar ve çıktığı kanallar yeniden görünüyordu.

**Sebepler**
1. Açılışta geçmiş veritabanındaki her pencere geri yükleniyordu; pencere kapatmak sadece ekrandan kaldırıyordu.
2. Sunucunun "otomatik gir" listesi kanaldan çıkınca güncellenmiyordu; çıkılan kanala her açılışta yeniden giriliyordu. Tersine, `/join` ile girilen kanal listeye eklenmediği için açılışta girilmiyordu.

**Çözüm**
- Uygulama hangi pencerelerin açık olduğunu hatırlıyor (özel konuşmalar ve içinde olunan kanallar) ve açılışta sadece onları geri getiriyor.
- Kapatılan pencerenin geçmişi saklanmaya devam ediyor; o kişi yeniden yazınca, kanala yeniden girince ya da pencere tekrar açılınca eski mesajlar da geliyor.
- Kanala girince "otomatik gir" listesine ekleniyor, çıkınca (pencere kapatma veya `/part`) listeden düşüyor. Atılma (kick) listeyi değiştirmez.
- ⋮ menüsünde yeni **Konuşmayı sil**: pencereyi kapatır ve o pencerenin bu bilgisayardaki geçmişini siler (onay sorar).
- Rust: `History::delete_buffer`, `Manager::history_delete`, FFI `history_delete` (testli).

**Doğrulama:** İki oturumlu test: `/part` yapılan kanal ve kapatılan özel konuşma yeniden açılışta gelmedi; `/join` yapılan kanala otomatik girildi; kapatılan kişi yeniden yazınca pencere eski mesajlarıyla döndü (yeni mesaj bir kez); "Konuşmayı sil" sonrası veritabanında o pencereye ait satır kalmadı.

**Not:** Bu sürüme ilk geçişte, eskiden açık kalan özel konuşmalar bir kez gelmez (açık pencere listesi henüz yoktur); kişi yazınca geçmişiyle geri gelir.

## 0.6.2: Cilalama, ikinci geçiş
Bütün ekranlar tek tek gezilip göze batanlar düzeltildi:
- **Sunucu kartı:** bulanık "gezegen" süsü kaldırıldı; baş harf rozeti + ad + durum, sade kart. Menü öğelerine simge, "Sunucuyu kaldır" kırmızı.
- **Sunucu Bilgisi penceresi:** üstte özet kartı (durum, adres ve TLS, takma ad, kanal sayısı, ping; Kanal listesi / Bağlan / Düzenle düğmeleri). Komut yazılan pencerede biçimlendirme düğmeleri gizli.
- **Kanal ve özel konuşma başlangıcı:** geçmişin en üstünde "#kanal kanalına hoş geldin" + konu ya da "X ile özel konuşmanın başlangıcı".
- **Katılma/ayrılma satırları:** kutulu büyük satırlar yerine tek, sakin satır. Önceki oturumlardan kalan "kanala girdiniz" satırları artık geri yüklenmiyor. "Önceki oturum" ayracı tarih ayracı gibi.
- **Kanal konusu:** "Duyuru" yerine "Konu", sade kutu.
- **Mesaj kutusu:** ipucu "#genel kanalına yaz" / "Delta kişisine yaz"; odaklanınca hafif vurgu kenarlığı.
- **Tema mesajları:** kart gösterildiğinde uzun tema kodu metinden gizleniyor.
- **YouTube kartı:** başlık alınamazsa adres yerine "YouTube videosu".
- **Açık tema:** seçili kanalın kapatma simgesi görünür oldu.
