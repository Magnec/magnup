# 0014: Barındırma Hetzner, Almanya (yerini 0031 aldı)

**Durum:** Kabul edildi (konum ve sunucu tipi açık)
**Tarih:** 2026-12-17

## Bağlam
Proje sahibi sunucunun Hetzner'de Frankfurt'ta olmasını istedi. Hetzner'in Frankfurt'ta kiralanabilir veri merkezi yok; Almanya'daki veri merkezleri Nürnberg ve Falkenstein'da. Frankfurt, Hetzner'in en büyük ağ bağlantı noktası (DE-CIX) ve bu üç konum arasında yüksek hızlı bağlantı var.

## Karar
- Sağlayıcı: Hetzner
- Konum: Almanya (Nürnberg veya Falkenstein); Türkiye'den gecikme açısından Frankfurt'a eşdeğer
- Magnup sunucusu sıfırdan açılan temiz bir makine olacak (bkz. 0017)

## Açık
- Nürnberg mü, Falkenstein mı?
- Hetzner Cloud (sanal) mı, dedicated mi? Başlangıç için Cloud önerildi.

## Sonuçları
- Sunucuya ihtiyaç v0.1 arkadaş grubu testine kadar doğmaz; geliştirme yerel bilgisayarlarda yapılır.
- Kurulum adımları `KURULUM.md` dosyasına yazılacak.
