# Tur 2: IRC tarafını güçlendirme

**Hedef:** Magnup'u günlük kullanılan bir IRC istemcisi olarak rahat hale getirmek.
**Bitti sayılma kriteri:** Proje sahibi uygulamayı birkaç gün boyunca günlük IRC istemcisi olarak kullanıyor; bildirimler, geçmiş, kanal listesi ve yoksayma sorunsuz çalışıyor.

İlgili karar: [0022](kararlar/0022-tur-2-irc-guclendirme.md)

## 1. Masaüstü bildirimleri
- Size özel mesaj geldiğinde veya mesajda nick'iniz geçtiğinde sistem bildirimi gösterilir.
- Bildirim sadece o pencere ekranda değilken veya uygulama arka plandayken çıkar.
- Bildirime tıklayınca ilgili pencere açılır.
- Ayarlar: bildirimler açık/kapalı.

## 2. Yerel mesaj geçmişi
- Mesajlar ve kanal hareketleri (katıldı, ayrıldı, konu, nick değişikliği) cihazda SQLite veritabanında saklanır.
- Uygulama yeniden açıldığında her pencerenin son 500 satırı geri gelir.
- Pencere başına en fazla 10.000 satır tutulur; eskiler silinir.
- Ayarlar: "Mesaj geçmişini kaydet" açık/kapalı. Kapatınca kayıt durur; "Tüm verilerimi sil" geçmişi de siler.
- Bir sunucu kaldırılınca onun geçmişi de silinir.
- Not: Veritabanı şimdilik şifresiz (mIRC loglarında olduğu gibi). Şifreleme açık soru olarak kaydedildi.

## 3. Kanal listesi
- Kanallar panelinde "Kanal listesi" düğmesi ve `/list` komutu.
- Sunucudaki kanallar kullanıcı sayısına göre sıralı listelenir (en fazla 2.000), ad ve konuya göre aranır, tek tıkla girilir.

## 4. Yoksayma listesi
- `/ignore nick`, `/unignore nick`, `/ignore` (listeyi gösterir). `*` ve `?` jokerleri desteklenir (örn. `spam*`).
- Yoksayılan kişilerin mesajları ve bildirimleri gösterilmez.
- Liste sunucu başına saklanır; sunucu menüsünden de yönetilir.

## Kapsam dışı
- Kanal geçmişinde yukarı kaydırınca daha eskileri yükleme (sonraki adım)
- Ses çalan bildirimler, sistem tepsisi
- Sunucu taraflı geçmiş (`chathistory`)

## İlerleme (2026-12-17)

| Özellik | Durum |
| --- | --- |
| Masaüstü bildirimleri | Bitti; bildirim servisiyle (dunst) denendi, özel mesaj bildirimi göründü |
| Yerel mesaj geçmişi | Bitti; uygulama yeniden açılınca geçmiş ve özel mesaj pencereleri geri geldi |
| Kanal listesi | Bitti; kanal panelindeki arama simgesi, sunucu menüsü ve `/list` |
| Yoksayma listesi | Bitti; `/ignore` sonrası yoksayılan kişinin mesajları gelmedi |
| Sürüm | 0.2.0 |

Testler: Rust tarafında 65 otomatik test (geçmiş, joker eşleşme, `/list`, yoksaymanın yeniden başlatmadan sonra korunması dahil).
