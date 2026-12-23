# 0005: Mobilde arka plan için WhatsApp modeli (push ile uyanma)

**Durum:** Kabul edildi
**Tarih:** 2026-12-15

## Bağlam
Proje sahibi uygulamanın WhatsApp gibi arka planda çalışmasını istedi. iOS uygulamaların arka planda sürekli bağlantı tutmasına izin vermez; Android'de de pil yönetimi bağlantıyı keser.

## Karar
- Uygulama arka planda sürekli bağlı kalmaz; push bildirimiyle uyanır (Android FCM, iOS APNs).
- Gelen aramalar için iOS'ta PushKit + CallKit, Android'de yüksek öncelikli FCM + tam ekran arama bildirimi.
- Görüşme sürerken ve radyo dinlerken uygun foreground service tipleri (Android) ve arka plan ses modu (iOS).
- Google servisi olmayan Android cihazlar için UnifiedPush; gerekirse kullanıcı onayıyla pil optimizasyonu muafiyeti.
- Bağımsız sunucular için bizim işlettiğimiz bir **push ağ geçidi**: sunucular içeriksiz veya şifreli bildirim gönderir, mesaj içeriği ağ geçidinden geçmez.

## Sonuçları
- Push v0.1 kapsamında değil (bkz. V0.1-KAPSAM.md); bu yüzden bire bir arama da push ile birlikte gelir.
- Klasik IRC sunucuları push göndermez; IRC hesapları varsayılan olarak sadece uygulama açıkken bağlıdır. İsteğe bağlı bouncer modu ileride.
