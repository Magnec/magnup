# 0053 — Sürüm 4.0.0 kapsamı: çok dil ve görüşmeler

Tarih: 2026-12-22 · Karar veren: proje sahibi

## Bağlam

Proje sahibi: "karşılıklı ses ve görüntülü konuşma kısmını optimize etmeni ve kanallardaki
kullanılan tüm komutların İngilizce olmasını istiyorum; yarın öbür gün multi dil olduğunda her
komut için ayrı ayrı uğraşmak gerekir; hatta multi dil özelliğini kod yazmadan önce
kurgulayalım."

Görüşmelerin teknik değerlendirmesi: `docs/GORUSME-ANALIZ-4-0.md`.

## A. Çok dil

- **Komutlar İngilizce**, her dilde aynı. Seçenek adları da İngilizce. Yalnızca açıklamalar
  çevrilir. **Türkçe adlar tamamen kaldırılır** (takma ad yok).
- Bu sürümde **altyapı + tam İngilizce**: uygulama, panel ve sunucunun ürettiği metinler çeviri
  dosyalarına taşınır; Türkçe ve İngilizce tam çalışır.
- İleride düşünülen diller: **Almanca, Rusça / Ukraynaca, Azerbaycan Türkçesi, Arapça / Farsça**.
  Altyapı baştan sağdan sola yazımı ve farklı çoğul kurallarını (ICU) destekler.
- **Dil seçimi:** cihaz dili; ayarlardan değişir; e-posta ve bildirimler için sunucuda saklanır.
- **Çeviri sitesi (Weblate):** sonra, kaynak deposu herkese açılınca. Dosya yapısı şimdi buna
  uygun kurulur.
- Tasarım ayrıntıları: `docs/COK-DIL.md`.

## B. Görüşmeler (bire bir arama ve sesli/görüntülü odalar)

Hepsi bu sürümde:

1. **Sunucu düzeltmeleri:** TCP gönderimi medyayı durdurmasın; "konuşuyor" bilgisi medya
   iş parçacığından çıkar, yalnızca odadakilere gider; ses için sıralama beklemesi kısalır;
   sessizdeyken paket gönderilmez, Opus DTX; sunucunun sıcak yolu (adres ve oda dizinleri,
   gereksiz kopyalar), katman başına ölçülen bit hızı. Ölçüm düzeneğiyle önce/sonra.
2. **Bağlantı değişince görüşme sürer:** WebSocket kopunca kısa bekleme süresi; ICE yeniden
   kurma; Wi-Fi ↔ mobil geçişte kendiliğinden toparlanma.
3. **Hızlı açılış + ses öncelikli:** çalarken hazırlık, adımlar aynı anda; kötü ağda görüntü
   durur ses kalır; görünmeyen ya da arka plandaki görüntü alınmaz.
4. **Telefon için:** sesli aramada kulaklık / hoparlör / Bluetooth seçimi ve yakınlık sensörü;
   Android'den katmanlı (simulcast) görüntü; uygulama arka plana geçince kamera kapanır ve
   diğerlerine bildirilir.
5. **Arama bildirimi:** uygulama kapalıyken ya da arka plandayken gelen arama telefona ulaşır,
   kilit ekranında tam ekran çalar (WhatsApp gibi).

Bu sürümde **olmayanlar** (sonraya): görüşmelerde uçtan uca şifreleme, H264/VP9, 443 üzerinden
TURN, yalnızca en yüksek sesli konuşanları iletme, medyayı birden çok çekirdeğe bölme.

## C. Sürüm

**4.0.0** (komut adları değiştiği için büyük numara).

## Ek (2026-12-22): tasarım onayı

- `docs/COK-DIL.md` onaylandı. Komut adları: son N mesajı silme **/clear**, kanaldan ayrılma
  **/leave**; tablonun geri kalanı belgede olduğu gibi.
- Uygulama sırasında yapılan sadeleştirme: sunucu kendi ürettiği metinleri (hata, sistem
  satırı, komut açıklaması, e-posta, push) bağlantının dilinde kurar; uygulama yalnız kendi
  arayüz metinlerini çevirir. Böylece iki taraf bağımsız çevrilir.

## Ek 2 (2026-12-22): son kararlar

- Bot mağazasındaki hazır botların komutları da **İngilizce** olur (/level, /giveaway…);
  açıklamaları çevrilir. Botu kurmuş sunucularda eski Türkçe adlar çalışmaz.
- Telsiz kanalında seslerin saklanma süresi **uygulamadan da** (kanal ayarları) değiştirilebilir.
- Sunucu programı derleme ayarlarıyla **küçültülür** (hata ayıklama bilgisi atılır; LTO).
- 3.1.0 paketleri silindi.
- Site gizlilik metni: gelen arama bildiriminin arayanın adını taşıdığı yazıldı.
