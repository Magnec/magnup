# 0045: Tur 13 kapsamı (site, belgeler, mobil kurulum, detay listesi)

**Durum:** Kabul edildi · **Tarih:** 2026-12-20

## Bağlam

1.4.0 sonrası proje sahibi: "ince detayları her zaman düşünelim … yeni eklediğimiz her şey
Magnup web sitesinde de olsun, eksik noksan bilgi olmasın." Ardından telefonda kurulum
sihirbazının ekran görüntülerini gönderdi (adım adları kesik, kartlarda kelimeler harf
ortasından bölünüyor, profil alanları sıkışmış, boş ekranda logo durum çubuğunun altında).

İnceleme sırasında sitenin 1.0 civarında kaldığı görüldü: "uçtan uca şifreleme yok" diyor
(1.3'ten beri özel mesajlar şifreli), kurulum ekranı `magnupd 0.8.0`, "40 metot" yazıyor;
oyunlar, ana sayfa, etkinlikler, radyo, yerel geçmiş şifreleme, simulcast ve IRC avatarı
hiç yok.

## Karar

Proje sahibi önerilen sırayı onayladı ("Önerdiğin şekilde devam edelim"):

1. **Detay kontrol listesi:** [DETAY-KONTROL.md](../DETAY-KONTROL.md). Her tur sonunda
   geçilir, sonucu tur belgesine yazılır.
2. **Mobil kurulum sihirbazı ve boş ekran** düzeltilir (telefonda tam ekran, kısa adım
   çubuğu, alt alta özellikler, resmi sunucu ilk seçenek, durum çubuğu payı).
3. **magnup.com** güncellenir (Türkçe ve İngilizce):
   - yeni bölümler: **Topluluk** (ana sayfa, mesaj kutusu, etkinlikler, radyo, kurallar ve
     duyurular), **Oyunlar**, **Geliştiriciler** (protokol, Oyun API'si ve SDK, botlar ve
     webhook'lar; Oyun API'si ayrı sayfa);
   - **Şifreleme** doğru bilgiyle (özel mesajlarda uçtan uca, yerel geçmiş şifreleme;
     sınırları açıkça);
   - yol haritası, SSS ve gizlilik metni (oyun sonuçları ve puanlar, tekrar kayıtları,
     şifreleme anahtarları, etkinlik katılımı);
   - sürüm ve metot sayısı derlemede kendiliğinden yazılır;
   - ekran görüntüleri yenilenir.
4. **Belge temizliği:** `ACIK-SORULAR.md` ve `SUNUCUYA-ERTELENENLER.md` güncellenir.

Sürüm **1.4.1** (yalnızca istemci ve site; protokol ve veritabanı değişmez).

Sonraki tur adayı: oyunlardaki eksikler (telefonda okey ıstakası, satrançta ön hamle ve ok,
tavlada geri al/onayla, tekrar izleyicide hamle listesi, çizim simgeler) ve IRC'de eski
geçmişin yüklenmesi. Windows/macOS ve iOS ayrı ele alınacak.
