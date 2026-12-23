# Yol haritası

Son düzenleme: 2026-12-21 (karar 0050; proje sahibi: "yol haritası: senin yeniden düzenlemen
bekleniyor"). Sitede: magnup.com/#roadmap. Sürüm geçmişi: [`CHANGELOG.md`](../CHANGELOG.md).

İlke: önce **gerçek kullanımda sağlamlık** (sunucu akıcılığı, telefonda deneme), sonra **daha çok
insana ulaşmak** (mağazalar, yeni platformlar, İngilizce arayüz), en son **büyük mimari adımlar**.

## 3.0 (çıktı, 2026-12-21)

Kapsam: [karar 0050](kararlar/0050-surum-3-0-kapsami.md).

- IRC'de istemci sertifikası (CertFP), SASL EXTERNAL, sertifikayla oper
- Dört kişilik oyunlarla turnuva: masa elemesi, puan ligi, İsviçre usulü masalar
- Damada satranç saati ve ön hamle; 101 okeyde yöresel kurallar (okey değiştirme, katlamalı açma,
  eşli 101, gösterge puanı)
- Topluluk oyunları uygulamanın içinde (Linux ve Android)
- Kullanıcı adı yazmadan passkey ile giriş
- Lua betikleri bot mesajlarını ve kendi botlarına yazılan özel mesajları görür
- Android'de ekran paylaşırken ses
- Sunucu akıcılığı: saklama süresi silmeleri, botlara giden olaylar, kilit ve sorgu denetimi
- irc.ayna.org önerilen ağların başında
- Kanaldaki mesajları toplu silme ve "Toplu mesaj silme" izni
- Lisans: AGPL-3.0 (karar 0049)

## 3.1 (çıktı, 2026-12-21)

Kapsam: [karar 0051](kararlar/0051-surum-3-1-kapsami.md). Yakındakiler (internetsiz yakın mesajlaşma: aynı Wi-Fi, Bluetooth, Wi-Fi Direct, elden ele) ve Güvendeyim yoklaması; telsiz kanalı; sunucu listesinde sıralama ve klasörler.

## 3.2 (çıktı, 2026-12-22)

Kapsam: [karar 0052](kararlar/0052-surum-3-2-kapsami.md). Yeniden tasarlanan mesaj kutusu; 3.0 incelemesinden kalanlar; güvenlik denetimi; kod temizliği ve hız.

## 4.0 (çıktı, 2026-12-22)

Kapsam: [karar 0053](kararlar/0053-surum-4-0-kapsami.md). Çok dil altyapısı ve tam İngilizce (uygulama, panel, sunucu); bütün komutlar İngilizce; görüşmelerde donma ve kopma düzeltmeleri, hızlı açılış, ses öncelikli, telefonda ses yönlendirme, Android simulcast, uygulama kapalıyken gelen arama.

## 4.1 (çıktı, 2026-12-23)

Kapsam: [karar 0056](kararlar/0056-guvenlik-taramasi.md), [0057](kararlar/0057-surum-4-1-0.md). Tam güvenlik taraması ve bütün bulguların düzeltilmesi; kayıt e-postasında yeniden deneme; imzalı güncellemeler; doğrulanmış arama bildirimleri.

## Sırada: 4.x (şimdi)

| İş | Neden |
|---|---|
| **Google Play** yayını (imzalı AAB hazır) | Android kullanıcılarına en kolay yol |
| **F-Droid** için Firebase'siz Android sürümü (bildirim: UnifiedPush ya da açık bağlantı) | Tamamen özgür yazılım kanalı; AGPL ruhu ve hibe başvuruları için güçlü |
| **Herkese açık kaynak deposu** (GitHub ya da Codeberg), katkı süreci | Lisans (karar 0049), topluluk katkısı, hibe |
| **Windows** masaüstü | En büyük masaüstü kitlesi; Flutter ve Rust çekirdeği hazır |

## Planlanan: 5.x

| İş | Not |
|---|---|
| **macOS** masaüstü | Windows'tan sonra; imzalama ve noter onayı gerekir |
| **iOS** | App Store kuralları ile AGPL'nin birlikte nasıl yürüyeceği önce netleşmeli (karar 0049: telif sahibi ek izin verebilir; dışarıdan katkı alınmadan önce karar verilmeli) |
| Sunucular arası **özel mesaj ve kanal paylaşımı** (federasyon) | Büyük mimari iş; önce ihtiyaç ve tasarım belgesi |
| **Telemetri** (karar 0006: şeffaf ve isteğe bağlı) | Proje sahibi: beklesin |

## Bilinen sınırlar (yol haritasında değil)

- Firefox ve Safari ekranı sessiz paylaşır (tarayıcı sınırı).
- Android'de ekran sesi yalnız Android 10+ ve izin veren uygulamalarda.
