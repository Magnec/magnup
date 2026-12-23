# Tur 23 — Windows istemcisi, 4.2.0 (karar 0058)

| İş | Konu | Durum |
|---|---|---|
| W | Windows uyarlaması: Flutter windows, Rust çekirdeği (MSVC), tepsi, bildirimler, WNS (uygulama + push ağ geçidi + sunucu), MSIX, GitHub Actions iş akışı | Kod yazıldı (dal `tur23-windows`); Windows'ta/CI'da denenmeyi bekliyor ([WINDOWS.md](WINDOWS.md) "Yalnız Windows'ta denenebilecekler") |
| — | Kodun GitHub'a gönderilmesi (yöntem proje sahibinden) | Bekliyor |
| — | İnceleme, 4.2.0 | Bekliyor |

## W: yapılanlar (özet)

- **Uygulama:** `app/windows/` (Flutter çalıştırıcısı, `com.magnup`, ad "Magnup", simge
  `assets/brand/ikon-1024.png`'den). Çalıştırıcıda tepsi simgesi ve menüsü, pencereyi
  kapatınca tepsiye gizleme, okunmamış işareti (tepsi + görev çubuğu), tek örnek
  (`WM_COPYDATA`), `magnup://` bağlantıları, WNS kanalı ve başlangıç görevi (C++/WinRT,
  ayrı kitaplık). Dart: `windows_shell.dart`, `windows_ops.dart`; Ayarlar → Bildirimler →
  Windows. Rust çekirdeği `magnup_ffi.dll` olarak exe'nin yanında; yükleyici Windows'ta
  ters bölü kullanır. Uygulama içi güncelleyici Windows'ta kapalı (Store günceller).
  `firebase_core` Windows'ta derlenmez (CMake'te stub), `jni` JDK'ya bağlanmaz.
- **Bildirim ağ geçidi:** `/v1/wake` için `kind: "wns"`; OAuth (Package SID + sır,
  `/etc/magnup-push/wns.json`), erişim anahtarı önbelleği, kanal adresi denetimi
  (`*.notify.windows.com`), toast'lar (mesaj, arama, aramanın kaldırılması).
- **Sunucu:** `push.register {kind: "wns"}`, kuyruğu olmayan uyandırma, hesabın dili;
  aramalar `mac` ile. PROTOCOL §37.
- **CI:** `.github/workflows/windows.yml` (paket, Windows testleri), `test.yml` (Linux).
- **Kararlar (küçük, uygulama ayrıntısı):** tepsi eklenti yerine yerel Win32 kodu (Linux
  derlemesine dokunmamak için); WNS'te arka plan görevi yerine Windows'un gösterdiği
  toast'lar; Windows kanallarına bekleme kuyruğu yok; başlangıç görevi kapalı başlar.


## 2026-12-23: GitHub Actions

GitHub erişimi bağlandı. İlk "Tests" çalışması başlamadı: GitHub, Magnec kuruluşunun ödeme
bilgisi ya da harcama sınırı nedeniyle işleri başlatmıyor ("recent account payments have failed
or your spending limit needs to be increased"). Proje sahibinin Billing & plans ayarını düzeltmesi
ya da depoyu herkese açması gerekiyor (herkese açık depolarda Actions ücretsiz).
