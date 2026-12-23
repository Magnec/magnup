# Tur 2c: Sohbet deneyimi

**Hedef:** Discord ve MSN'den alışık olunan sohbet rahatlığını Magnup'a getirmek.
İlgili kararlar: [0024](kararlar/0024-medya-onizleme-ve-tepkiler.md), [0025](kararlar/0025-titretme-animasyon-ne-dinliyorum.md)

## Proje sahibinin seçtikleri
1. Emoji tepkileri (Discord gibi): mesajın üzerine gelince tepki düğmesi, altta tepki sayaçları
2. Resim ve video önizlemeleri; YouTube kartı (tarayıcıda açılır)
3. Tıklanabilir öğelerde el imleci
4. Seslenme: adınız geçince belirgin görünüm (altın kenar, `@nick` etiketi) ve bildirim; mesajdaki nick'ler renkli
5. Tıklanabilir bağlantılar
6. Yanıtla / alıntı
7. "Yeni mesajlar" çizgisi ve "Bugün / Dün" tarih ayraçları
8. Mesajlarda arama
9. "Yazıyor..." göstergesi
10. Uzakta (away) durumu: profil menüsünden; uzaktaki kullanıcılar soluk görünür
11. Özel vurgu kelimeleri
12. Sesli bildirim
13. Ne dinliyorum (MSN gibi)
14. Titretme ve animasyonlar (MSN gibi): su balonu, konfeti, kalpler, alkış

## Kapsam dışı
- YouTube'u uygulama içinde oynatma (karar 0024)
- Mesaj düzenleme/silme: IRC'de karşılığı yok; Magnup sunucusuyla gelecek

## İlerleme (0.4.0)

| # | Özellik | Durum | Not |
|---|---|---|---|
| 1 | Emoji tepkileri | ✅ | Üzerine gelince 3 hızlı tepki + seçici; altta sayaç çipleri (kimlerin verdiği ipucunda). Sunucu `message-tags` desteklemiyorsa düğme gizli. Geçmişten de geri yükleniyor. |
| 2 | Önizlemeler | ✅ | Resim (tıklayınca büyük görünüm), video dosyası (tıklayınca uygulama içinde oynar, media_kit), YouTube kartı (başlık oEmbed'den, tıklayınca tarayıcı). Ayardan kapatılabilir. |
| 3 | El imleci | ✅ | Nick, avatar, bağlantı, önizleme, tepki çipi, üye listesi, durum menüsü |
| 4 | Seslenme görünümü | ✅ | Altın sol kenar + arka plan; kendi adınız `@nick` etiketi; kanaldaki nick'ler renkli |
| 5 | Tıklanabilir bağlantılar | ✅ | `http(s)://` ve `www.`; sondaki noktalama bağlantıya dahil edilmez |
| 6 | Yanıtla | ✅ | Yanıt şeridi, mesajın üstünde alıntı satırı. Destek yoksa `nick: mesaj` |
| 7 | Yeni mesajlar çizgisi, tarih ayraçları | ✅ | Pencereden çıkınca çizgi silinir |
| 8 | Arama | ✅ | Başlıktaki büyüteç; mesaj ve kişi adında arar, eşleşen kısım sarı |
| 9 | Yazıyor... | ✅ | 3 sn'de bir `active`, gönderince `done`; 6 sn sonra kendiliğinden kaybolur |
| 10 | Uzakta | ✅ | Üstteki profil menüsü: Çevrimiçi / Uzakta / Uzakta mesajı. Bağlı tüm sunuculara uygulanır; `/away` ile de eşlenir. Uzaktakiler soluk + ay simgesi |
| 11 | Vurgu kelimeleri | ✅ | Ayarlar → Vurgu kelimeleri (virgülle) |
| 12 | Sesli bildirim | ✅ | Seslenme/özel mesaj (pencere arkadayken) ve titretmede; kendi ürettiğimiz sesler |
| 13 | Ne dinliyorum | ✅ | Linux'ta MPRIS ile (Spotify, Rhythmbox, VLC, tarayıcı...). Üst çubukta gösterilir; `/np`, profil menüsü veya mesaj kutusundaki nota düğmesiyle paylaşılır |
| 14 | Titretme, animasyonlar | ✅ | Özel mesajda titret düğmesi ve animasyon menüsü (su balonu atan çocuk, konfeti, kalpler, alkış). Pencere başına 15 sn sınırı. Gelenler ayardan kapatılabilir |

### Doğrulama
- `cargo test` (75 test) ve `cargo clippy` temiz, `flutter analyze` temiz (yalnız `material.dart` uyarısı).
- Demo sunucuya "Pixel" botu eklendi: mesajınıza tepki verir, "yazıyor" gösterip yanıtlar, resim ve YouTube bağlantısı paylaşır, özelden yazınca sizi titretip su balonu atar. Hepsi ekran görüntüleriyle denendi.
- Denenemeyenler: "Ne dinliyorum" (test makinesinde müzik çalar yok), ses çıkışı (ses kartı yok), YouTube küçük resmi ve başlığı (test ortamının internet kısıtı). Kod yolu basit; proje sahibinin makinesinde denenmeli.

### Teknik notlar
- media_kit derlemede GitHub'dan mimalloc indirmek istiyor; gerekmediği için `app/linux/CMakeLists.txt` içinde kapatıldı (çevrimdışı derleme çalışsın diye).
- `.deb` artık `libmpv2 | libmpv1` paketine bağımlı (video ve ses için).
- Test sunucusu artık sabit saat yerine gerçek saati gönderiyor.
