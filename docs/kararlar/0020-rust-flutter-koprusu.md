# 0020: Rust-Flutter köprüsü: JSON mesajlı sade C arayüzü

**Durum:** Onay bekliyor
**Tarih:** 2026-12-17

## Bağlam
Teknoloji planında Rust çekirdeğini Flutter'a bağlamak için `flutter_rust_bridge` (kod üreteci) öngörülmüştü. Çalışma ortamında Flutter kurulamadığı için (Team planında alan adı izni uygulanmıyor) Flutter kodu burada derlenip test edilemiyor; proje sahibi kendi Ubuntu bilgisayarında derliyor.

`flutter_rust_bridge` derleme sırasında kod üretir; üreteç sürümü, Rust sürümü ve Dart paket sürümü birbirine uymazsa hata verir. Kodu çalıştırmadan yazarken bu, uzaktan çözülmesi zor hatalar demek.

## Seçenekler
| Seçenek | Artı | Eksi |
| --- | --- | --- |
| `flutter_rust_bridge` | Tipler otomatik, async akışlar doğrudan Dart'a | Kod üreteci, sürüm uyumu; burada doğrulanamaz |
| **Sade C arayüzü + JSON** | 4 fonksiyon, kod üreteci yok; Rust tarafı burada tam test edilir; Dart tarafı sadece `dart:ffi` | Tipler elle eşlenir; olaylar 50 ms aralıkla çekilir |

## Öneri
Sade C arayüzü (`crates/magnup-ffi`):
- `magnup_init(veri_klasoru)`: çekirdeği başlatır
- `magnup_call(json)`: komut gönderir, JSON yanıt alır (hesap ekle, bağlan, mesaj yaz...)
- `magnup_poll()`: biriken olayları JSON dizisi olarak alır
- `magnup_free(ptr)`: Rust'ın verdiği metni serbest bırakır

Olayların 50 ms aralıkla çekilmesi sohbet için fark edilmeyecek bir gecikme. Proje büyüdüğünde, Flutter burada derlenebildiğinde ya da tipler çoğaldığında `flutter_rust_bridge`'e geçmek mümkün: sadece köprü katmanı değişir, çekirdek ve arayüz aynı kalır.

## Bekleyen
Proje sahibinin onayı. Uygulama bu öneriyle yazılmaya başlandı, çünkü sonradan değiştirmesi ucuz.
