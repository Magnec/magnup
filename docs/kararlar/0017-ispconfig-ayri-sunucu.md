# 0017: Magnup sunucusunda ISPConfig kullanılmaz

**Durum:** Kabul edildi
**Tarih:** 2026-12-17

## Bağlam
Proje sahibi web yönetim paneli olarak ISPConfig kullanıyor.

## Karar
- Magnup sohbet sunucusu ISPConfig'siz, temiz bir makinede çalışır.
- `magnup.com` tanıtım sitesi ve e-postalar ISPConfig'li mevcut sunucuda kalabilir.
- DNS'te `chat.magnup.com`, `turn.magnup.com` gibi alt alan adları Magnup sunucusuna yönlendirilir.

## Gerekçe
443 portu çakışması, ISPConfig ve sunucu güvenlik duvarı kurallarının birbirini ezmesi, gereksiz servislerin kaynak tüketimi ve saldırı yüzeyi, aynı makinedeki web yükünün sesli odalarda takılmaya yol açması.

## Sunucu yönetimi nasıl yapılır
| Katman | Araç |
| --- | --- |
| Uygulama içi (kullanıcı, kanal, ban) | Uygulamada yönetici menüleri, Magnup web paneli, `magnup admin` komutları |
| Sunucu (kaynak, log, güncelleme) | Cockpit (Ubuntu web paneli), `magnup` yönetim scripti |
| Makine (büyütme, snapshot, kurtarma) | Hetzner konsolu |
| Çalışma takibi | Uptime Kuma |

Yönetim panelleri internete açık olmaz: Hetzner güvenlik duvarında sadece belirli IP'lere izin veya Tailscale.

## Açık
Magnup web yönetim panelinin basit bir sürümü v0.1'de olsun mu? (bkz. ACIK-SORULAR.md)
