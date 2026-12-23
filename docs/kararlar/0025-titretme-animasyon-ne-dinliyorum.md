# 0025: Titretme, animasyonlar ve "ne dinliyorum"

**Durum:** Kabul edildi
**Tarih:** 2026-12-18

## Bağlam
Proje sahibi MSN Messenger'daki ekran titretme, ekrana su balonu atan çocuk gibi animasyonlar ve "ne dinliyorum" özelliğini istedi.

## Karar
- **Titretme:** Özel mesaj penceresinden gönderilir. Karşı tarafın Magnup penceresi sarsılır ve kısa bir ses çalar. IRC'de CTCP `NUDGE` olarak gider; Magnup kullanmayanlar için karşılığı yoktur. Kötüye kullanımı önlemek için 15 saniyede bir gönderilebilir.
- **Animasyonlar:** Su balonu, konfeti, kalpler ve alkış. Ekranın üstünde birkaç saniyelik tam ekran animasyon olarak oynar. **MSN'in çizimleri kullanılmaz** (Microsoft'a ait); tüm animasyonlar uygulamanın kendi çizimleridir. CTCP `MAGNUPWINK <ad>` olarak gider; özel mesajda ve kanalda kullanılabilir, 15 saniyede bir sınırlıdır.
- Gelen titretme ve animasyonlar ayarlardan kapatılabilir.
- **Ne dinliyorum:** Linux'ta çalan şarkı, medya oynatıcıların ortak arayüzü MPRIS (D-Bus) üzerinden okunur: Spotify, Rhythmbox, VLC, tarayıcılar. Üst menüdeki profil alanında görünür. IRC'de başkalarına otomatik iletme yolu olmadığı için `/np` komutuyla ya da profil menüsünden kanala paylaşılır (mIRC'deki "now playing" gibi). Magnup sunucusu gelince durum olarak otomatik görünecek.
