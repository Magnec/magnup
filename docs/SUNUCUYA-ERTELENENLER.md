# Sunucu işine ertelenenler

> **Durum (2026-12-20, 1.4):** Aşağıdakilerin çoğu yapıldı; her maddenin yanında hangi sürümde
> geldiği yazıyor. Gerçekten kalanlar en altta "Hâlâ açık" bölümünde.

Proje sahibi: "önce cilalayalım, sunucu işine girince bu dediklerini de yapalım, aklında tut." (2026-12-18)

## Avatar ve profil paylaşımı (Magnup kullanıcıları arasında) — 1.3.0'da yapıldı (IRC avatarı, `irc_avatars`; resim chat.magnup.com'da, IRC'de kısa kimlik)
Hedef: İki kişi de Magnup kullanıyorsa, sunucu IRC de olsa `magnupd` de olsa birbirlerinin avatarını görsün.

Tasarım (konuşuldu, onaylandı, sonra yapılacak):
- **Avatar servisi** `magnup.com` üzerinde (Rust, `magnupd` deposunun parçası). Avatar 256 piksele küçültülüp yüklenir, karşılığında içerik özetinden (hash) oluşan kısa bir kimlik alınır.
- **IRC'de kimlik paylaşımı, resim değil:**
  - message-tags destekleyen sunucularda mesajlara istemci etiketi: `+magnup.com/avatar=<kimlik>`. Ekstra trafik yok.
  - Desteklemeyenlerde ilk görüldüğünde CTCP `MAGNUPPROFILE` sorusu (hız sınırlı, önbellekli).
- Diğer Magnup'lar resmi bir kez indirip önbelleğe alır; kimlik değişince günceller.
- Aynı yolla "hakkımda", "ne dinliyorum" durumu da paylaşılabilir.
- Gerekenler: yükleme boyut/sayı sınırı, uygunsuz içerik için şikâyet ve silme, KVKK/GDPR metni, onboarding'de "avatarımı paylaşma" seçeneği.
- Taklit riski: takma adı alan o anki avatarı gösterir. NickServ ile giriş yapmışlara "doğrulandı" işareti.
- IRCv3 `draft/metadata-2` destekleyen ağlarda avatar oradan da yayınlanabilir.

## Diğer
- ~~Sabitlenmiş mesajlar~~ → 0.9.0
- ~~Dosya, resim, sesli mesaj gönderme~~ → 0.7.0 / 1.0.0
- ~~Mesaj dizileri, forum kanalları~~ → 0.9.0 / 1.0.0
- ~~Roller, izinler, davet bağlantıları~~ → 0.8.0 / 1.0.0
- ~~Okundu bilgisi, cihazlar arası eşleme, sunucudan geçmiş~~ → 0.7.0
- ~~Özel emoji, botlar ve webhook'lar~~ → 0.9.0
- ~~Mobil anlık bildirim~~ → 1.0.0 (push.magnup.com)


## 0.7.0 sonrası (Tur 5'ten kalanlar)
- ~~**Gömülü TURN sunucusu:**~~ → 0.9.0. UDP'nin kapalı olduğu ağlarda ses için. Şimdilik sunucu ICE-lite ve tek UDP portu kullanıyor.
- **Uzun sohbetlerde ses satırlarının yeniden kullanımı:** biri odadan çıkınca SDP'deki satırı boşa çıkıyor; çok uzun oturumlarda satır sayısı artar. Sonra yeniden kullanılacak.
- **Anahtarlık yoksa oturum jetonu:** Secret Service olmayan masaüstlerinde jeton yalnızca uygulama açıkken bellekte durur; her açılışta yeniden giriş gerekir (IRC parolalarıyla aynı davranış).
- ~~**Mesaj arama sunucuda:**~~ → 0.9.0. şimdilik arama yalnızca ekrandaki mesajlarda.
- ~~**Daha eski mesajları kaydırarak yükleme:**~~ → Magnup sunucularında yapıldı; IRC'de 500 satır sınırı hâlâ açık. çekirdekte `loadOlder` hazır, arayüze bağlanacak.

## Hâlâ açık (2026-12-20)

- **Uzun sesli oturumlarda SDP satırlarının yeniden kullanımı** (doğrulanmadı; ölçülüp karar verilecek).
- **Anahtarlık olmayan masaüstlerinde oturum jetonu** yalnızca bellekte.
- **IRC'de 500 satırdan eski geçmiş** (Magnup sunucularında yukarı kaydırınca yükleniyor).
