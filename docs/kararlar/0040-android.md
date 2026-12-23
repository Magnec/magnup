# 0040 — Android uygulaması ve bildirimler

Tarih: 2026-12-18 · Durum: Kabul edildi (proje sahibi seçti)

## Kararlar

| Konu | Karar |
|---|---|
| Uygulama kimliği | `com.magnup.app` (Google Play'e yüklendikten sonra değişmez) |
| En düşük sürüm | Android 8 (API 26) |
| Bildirim içeriği | **İçerik gitmez.** FCM ya da UnifiedPush üzerinden giden bildirim yalnızca "bu sunucuda yeni bir şey var" der; uygulama uyanır, mesajı sunucudan kendisi çeker ve bildirimi telefonda kendisi oluşturur. Google ve UnifiedPush dağıtıcısı gönderen adını ya da metni görmez. |
| Arka plan | **Kullanıcı seçer.** Varsayılan: bildirimle uyanma (pil dostu). Ayarlardan "her zaman bağlı" açılabilir; o zaman kalıcı bir bildirimle ön plan hizmeti çalışır (IRC kullananlar için gerekli). Sesli odadayken her durumda ön plan hizmeti çalışır. |
| Bildirim yolu | Google servisli cihazlarda FCM, olmayanlarda UnifiedPush (karar 0039). FCM anahtarı magnup.com'un ağ geçidinde (`push.magnup.com`) durur; başka sunucular FCM'e bu ağ geçidi üzerinden ulaşır. UnifiedPush adresine `magnupd` doğrudan gönderir. |
| Dağıtım | Google Play ve magnup.com'dan APK (karar 0039) |

## Neden

- İçeriğin gitmemesi projenin gizlilik ilkesiyle uyumlu; bunun bedeli, bildirimin birkaç saniye geç görünebilmesi.
- Android 8 telefonların büyük çoğunluğunu kapsar ve bildirim kanalları ile ön plan hizmeti kuralları bu sürümden itibaren aynı.
- Sürekli bağlantıyı herkese zorlamak pili tüketir; IRC ise bildirimle uyandırılamaz. Seçimi kullanıcıya bırakmak ikisini de karşılar.
