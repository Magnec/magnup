# Tur 13: site, belgeler, mobil kurulum, detay listesi (1.4.1)

Karar: [0045](kararlar/0045-tur-13-kapsami.md) · Durum: Tamamlandı (1.4.1)

| # | İş | Durum |
|---|---|---|
| 1 | Detay kontrol listesi ([DETAY-KONTROL.md](DETAY-KONTROL.md)) | Tamam |
| 2 | Telefonda kurulum sihirbazı ve boş ekran | Tamam |
| 3 | Belge temizliği (açık sorular, ertelenenler) | Tamam |
| 4 | magnup.com: yeni bölümler, doğru şifreleme bilgisi, yol haritası, SSS, gizlilik, Oyun API sayfası, otomatik sayılar, ekran görüntüleri (TR + EN) | Tamam |
| 5 | Detay kontrolü, bağımsız inceleme, 1.4.1 paketleri | Tamam |

## 2. Telefonda kurulum sihirbazı ve boş ekran

Proje sahibinin gönderdiği ekran görüntülerindeki sorunlar ve çözümleri:

| Sorun | Çözüm |
|---|---|
| Adım adları kesiliyor ("Bildirin…") | Telefonda "Adım 2 / 6 · Profil" ve bölümlü ilerleme çizgisi; masaüstünde dar alanda yalnızca o anki adımın adı |
| Özellik kartlarında kelimeler harf ortasından bölünüyor | Telefonda kartlar alt alta, simge yanında başlık ve açıklama; geniş ekranda eşit yükseklikte dörtlü ızgara |
| "yakında Magnup sunucuları da" (eskimiş) | Yeni metin; özellikler: sohbet (Magnup + IRC), sesli ve görüntülü, topluluk ve oyun, senin tarzın |
| Profil adımında alanlar sağda dar bir sütuna sıkışmış | Dar ekranda resim üstte, alanlar altta tam genişlikte |
| Tema kartları tek sütun, sağda boşluk | Tema ve görünüm kartları sığdığı kadar sütun, kalan genişliği paylaşır; telefonda Modern/Klasik tam genişlik |
| Sihirbaz telefonda yüzen kart (üstte ve altta boşluk) | Telefonda tam ekran, SafeArea; "Geri" simge düğmesi |
| Boş ana ekranda logo ve zil durum çubuğunun altında | Ana ekran düzenlerine SafeArea; telefonda hızlı kartlar alt alta |

Ek olarak bulunup düzeltilenler:
- Sunucu adımı yalnızca IRC ağlarını öneriyordu ("Magnup sunucusu açılınca burada ilk
  sırada olacak"): **Magnup resmi sunucusu** (chat.magnup.com) ilk seçenek; ekleyince
  sihirbaz son adıma geçer. Tarayıcıda (IRC'ye bağlanamaz) IRC ağları gösterilmiyor.
- Son adımdaki ipuçları: klavye kısayolları (Ctrl+K, Tab) yalnızca klavyeli cihazda; oyun
  ipucu eklendi; anahtar sütunu hizalı.
- "Masaüstü bildirimleri" → "Bildirimler" (telefonda da görünüyor); açıklamaya aramalar eklendi.
- "sol üstteki + düğmesi" (telefonda öyle bir düğme yok) → "Sunucu ekle".
- Web uygulamasında sunucu listesi ve sağ üst, sunucunun adresini ("127.0.0.1:18080",
  "10") gösteriyordu: artık sunucunun kendi adı (ör. "Magnup Topluluğu", "MT").
- Giriş yapılmamış sunucuda "0 çevrimiçi" yerine "Giriş bekleniyor".

## 4. magnup.com

Yeni sıra: 01 Platform · 02 İletişim · 03 **Topluluk** · 04 **Oyunlar** · 05 Gizlilik ve
**şifreleme** · 06 **Geliştiriciler** (eski Protokol bölümü + Oyun API'si + botlar) · 07 Sunucu
kur · 08 Uygulama · 09 Yol haritası · 10 İndir · 11 Sorular.

- **Yeni sayfalar:** `/oyun-api` (docs/OYUN-API.md) ve `/sifreleme` (docs/SIFRELEME.md);
  `/protokol` ile aynı şablondan (`site/doc.tpl.html`, `site/build_doc.py`). Üst menü, alt
  bilgi, simgeler ve İngilizce metinler `index.html`'den alınır; depo içi bağlantılar sayfaya
  çevrilir ya da düz yazı olur; iç karar numaraları gösterilmez.
- **Kendiliğinden güncellenen sayılar:** kurulum ekranındaki `magnupd X.Y.Z` ve protokoldeki
  metot sayısı paketlerken yazılır (`data-auto`). Bir daha "0.8.0" ya da "40 metot" kalmaz.
- **Doğru şifreleme bilgisi:** özel mesaj metinleri uçtan uca şifreli (isteğe bağlı); neyin
  şifrelenmediği (kanallar, dosya/resim/sesli mesaj, tepkiler, okundu, üst veri, IRC), ileri
  gizlilik ve anahtar doğrulamanın olmadığı açıkça yazıyor. SSS ve gizlilik metni de öyle.
- **Gizlilik metni:** etkinlikler, oyun sonuçları ve tekrar kayıtları (masa sohbeti
  kaydedilmez), şifreleme anahtarları, IRC'de profil resmi, radyo (yayın doğrudan istasyondan),
  topluluk oyunları; anahtarlık olmayan ortamlar.
- **Telefonda menü** (önceden telefonda hiç gezinme yoktu), dil düğmelerinde `aria-pressed`,
  İngilizce modda resim açıklamaları da İngilizce, JS kapalıyken içerik görünür, indirme
  listesi okunamazsa "İndirilenler" bağlantısı, soluk yazı karşıtlığı 4.6:1.
- **Yeni ekran görüntüleri:** ana sayfa, oyun salonu, tavla, satranç, okey (1600 × 940).

## Detay kontrolü (DETAY-KONTROL.md)

- **Durumlar:** boş ana ekran (resmi sunucuya katıl / başka sunucu ekle), giriş yapılmamış
  sunucu ("Giriş bekleniyor"), indirme listesi okunamazsa bağlantı. ✔
- **Ekranlar:** sihirbaz ve boş ekran 390 px ve 1024 px; site 390 px ve 1440 px. ✔
- **Erişilebilirlik:** site karşıtlığı düzeltildi, menü düğmesi etiketli ve klavyeyle (Esc)
  kapanıyor; resim açıklamaları iki dilde. ✔
- **Canlı kullanım — bulunan hata:** 1.3.0'dan beri `ready` içindeki `events`, `stations` ve
  `inbox_unread` alanları istemcide yanlış yere (başka bir olayın içine) düşmüştü: girişte ana
  sayfada **yaklaşan etkinlikler boş**, **Radyo sekmesi yok**, **gelen kutusu rozeti 0**
  görünüyordu (yeni bir etkinlik gelene kadar). Düzeltildi; aynı türden başka kayma aranıp
  bulunmadı.
- **Metin:** sihirbazda "siz" → "sen", “…” tırnaklar, "kanalda paylaş", "Seçtiğin anda";
  puan başlangıcı belgelerde ve lobide 1000 yazıyordu, doğrusu (kod ve karar 0044) **1200,
  Gümüş**: düzeltildi.
- **Yan etkiler:** belgeler, protokol, site (TR+EN), gizlilik metni. ✔
- **Son bakış:** bağımsız inceleme (site + telefon ekranları). P1 bulguları düzeltildi:
  "Windows, macOS yakında" belirsizliği, rütbe/puan cümlesi, simulcast iddiası (Android'den tek
  katman olduğu yazıldı, plana eklendi), şifreleme kutusunun eksikleri, "IRC köprüsü" yerine
  "IRC desteği", IRC avatarının koşulu, anahtarlık iddiaları, web'de olmayan IRC seçeneğinden
  söz eden alt başlık. Lobide masa oyunları artık üçü yan yana.

## Açık kalanlar
- Uygulamada Android 13+ bildirim izni uygulama açılışında soruluyor; sihirbazdaki anahtarla
  bağlanmadı.
- ~~Eski `site/protokol.tpl.html` ve `site/build_protokol.py`~~: proje sahibinin onayıyla silindi.
- Sitedeki bazı ekran görüntüleri (sohbet, sesli oda, temalar, kurulum, panel) 0.9–1.0 dönemine
  ait; yeni görünümle tutarlı ama ileride yenilenebilir.
