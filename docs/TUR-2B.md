# Tur 2b: Kanal yönetimi ve bildirimler

**Hedef:** IRC'de kanal ve kullanıcı yönetimi için gereken her şeyin uygulamada, menülerle ve komutlarla yapılabilmesi.
İlgili karar: [0023](kararlar/0023-kanal-yonetimi-ve-servisler.md)

## Kullanıcı işlemleri
Kullanıcı listesinde veya sohbette bir nick'e sağ tıklayınca (mobilde uzun basınca) açılan menü:
- Profil (whois): adres, gerçek ad, sunucu, hesap, kanallar, boşta kalma süresi, operatör ve güvenli bağlantı bilgisi
- Özel mesaj
- Op ver/al (+o/-o), HalfOp ver/al (+h/-h), Voice ver/al (+v/-v)
- Kanaldan at (kick), banla, at ve banla
- ChanServ: AOP/SOP/VOP listesine ekle
- Yoksay

## Kanal ayarları
Kanal başlığındaki menüden "Kanal ayarları":
- **Genel:** konuyu düzenleme; modlar: +n (dışarıdan mesaj yok), +t (konuyu sadece oplar değiştirir), +m (moderasyonlu), +i (davetle giriş), +s (gizli), +p (özel), +k (anahtar), +l (kişi sınırı). Op değilseniz sadece görüntülenir.
- **Ban listesi:** banları görme, kaldırma, yeni maske ekleme.
- **Erişim:** ChanServ AOP/SOP/VOP listelerini görme, ekleme, silme.
- **Bilgi:** ChanServ INFO; kanal kurucusu (founder) ve kayıt bilgileri.

## Komutlar
`/whois nick`, `/op`, `/deop`, `/hop`, `/dehop`, `/voice`, `/devoice`, `/kick nick [sebep]`, `/ban nick|maske`, `/kb nick [sebep]`, `/unban maske`, `/mode`, `/invite nick [#kanal]`, `/cs` veya `/chanserv`, `/ns` veya `/nickserv`, `/msg ChanServ ...`

## Bildirimler
- Uygulama içi baloncuk (sağ üstte, birkaç saniye sonra kaybolur, tıklayınca ilgili pencere açılır).
- Üst menüdeki zil: son bildirimlerin listesi ve okunmamış sayısı.
- Masaüstü bildirimleriyle aynı olaylar: özel mesaj, adınızın geçmesi, kanaldan atılma.

## Kapsam dışı
- Radyo: proje sahibinin cevabı bekleniyor.
- Ban istisnaları (+e) ve davet istisnaları (+I) listeleri.

## İlerleme (2026-12-18)

| Özellik | Durum |
| --- | --- |
| Kullanıcı menüsü (sağ tık / uzun bas / tıklama) | Bitti; yetkiye göre op, halfop, voice, at, banla, ChanServ, yoksay |
| Whois profil kartı | Bitti |
| Kanal ayarları: konu, modlar (+n +t +m +i +s +p +k +l) | Bitti; op değilseniz salt okunur, +t açıksa konu kilitli |
| Ban listesi: görme, ekleme, kaldırma | Bitti |
| ChanServ erişim listeleri (AOP/SOP/VOP) | Bitti; ortak komutlar |
| Kanal bilgisi ve kurucu | Bitti; ChanServ INFO yanıtından ayıklanıyor |
| Yönetim komutları (`/whois /op /voice /kick /ban /kb /unban /mode /invite /cs /ns ...`) | Bitti, testli |
| Uygulama içi bildirimler: baloncuk + zil listesi | Bitti; tıklayınca ilgili pencere açılıyor |
| Kanaldan atılınca bildirim | Bitti |
| Sürüm | 0.3.0 |

Testler: Rust tarafında 71 otomatik test. Ekran görüntüleriyle demo sunucuda doğrulandı.

### Bilinen sınırlar
- Ban maskesi için kullanıcının adresi, o kişiyi bir mesajında, kanala girişinde ya da whois'te görmüş olmayı gerektirir; görülmediyse `nick!*@*` kullanılır.
- Atheme kullanan ağlarda AOP/SOP/VOP komutları ağın ayarına bağlıdır.
