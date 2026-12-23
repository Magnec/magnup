# 0003: Arayüz Flutter ile yazılır

**Durum:** Kabul edildi
**Tarih:** 2026-12-16

## Bağlam
Masaüstü (Windows, macOS, Linux) ve mobil (Android, iOS) uygulamaların tek kod tabanından çıkması isteniyor.

## Seçenekler
| Seçenek | Artı | Eksi |
| --- | --- | --- |
| **Flutter + flutter_rust_bridge** | Tek arayüz, 5 platform; Rust köprüsü olgun; `flutter_webrtc` tüm platformlarda | Dart öğrenmek gerekir |
| React Native + UniFFI | Native his, React bilgisi | Masaüstü zayıf, Linux pratikte yok |
| React + Tauri 2 | Rust ile en doğal entegrasyon, web istemcisine kolay geçiş | Mobil desteği yeni; push, CallKit, arka plan için native eklenti yazmak gerekir |
| Native (Swift + Kotlin) | En iyi mobil deneyim | 3 ayrı arayüz |

## Karar
Flutter. React seçenekleri değerlendirildi, proje sahibi Flutter'da karar kıldı.

## Sonuçları
- Durum yönetimi için Riverpod önerildi (küçük ayrıntı, uygulamada netleşecek).
- Dart tarafı sadece gösterir; iş mantığı Rust çekirdeğinde.
