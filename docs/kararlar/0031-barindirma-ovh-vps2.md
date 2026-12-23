# 0031: Barındırma — Hetzner Cloud CX23, Almanya (0014'ü günceller)

**Durum:** Kabul edildi (proje sahibi kararı bana bıraktı: "sen karar ver")
**Tarih:** 2026-12-18
**Yerine geçtiği:** [0014](0014-barindirma-hetzner.md)

## Bağlam
- Hetzner'de 2026'da iki fiyat artışı oldu; ucuz CX/CAX paketleri Eylül–Kasım 2026 boyunca satın alınamıyordu. Satın alınabilen CPX22 (2 vCPU, 4 GB) ayda yaklaşık €20.
- Değerlendirilen diğer seçenek: Türkiye'de bir VDS (4 çekirdek, 8 GB, 434,50 ₺ + KDV). Ucuz ve trafik sınırsız; ama işlemci 2016 kuşağı, DDoS/IPv6/yedek bilgisi belirsiz ve Türkiye'de barındırma 5651 kapsamındaki yükümlülükler, erişim engeli ve veri talepleri açısından daha açık.
- OVHcloud VPS-2: 4 vCore, 8 GB RAM, 75 GB NVMe, 1 Gbps, sınırsız trafik (Avrupa), haftalık yedek, Anti-DDoS, IPv4 + IPv6, %99,9 SLA; "$8,50'den başlayan" fiyat.

## Karar
- Sağlayıcı: **OVHcloud, VPS-2.**
- Konum: **Avrupa** — Almanya veri merkezi seçilebiliyorsa Almanya, değilse Fransa (Strasbourg, Türkiye'ye daha yakın).
- İşletim sistemi: en yeni Ubuntu LTS. Giriş: SSH anahtarı.
- Avrupa'da kalma gerekçesi (0014) aynen geçerli.

## Sonuçlar
- Kurulum betiği (`install.sh`) sağlayıcıdan bağımsız yazılır; ileride taşımak kolay.
- Büyütme tek tıkla mümkün, küçültme yeni paket ve taşıma ister: küçükten başlanır.
- Asıl yayına çıkmadan önce yasal konum (Türkiye'deki yükümlülükler) bir hukukçuyla değerlendirilmeli: [ACIK-SORULAR.md](../ACIK-SORULAR.md).

## Güncelleme (2026-12-18): netcup VPS Lite 2 G12.5s
Proje sahibi "makineleri hızlı, güvenilir" başka bir firma sordu; netcup (Almanya, Nürnberg; sahibi Anexia, ISO 27001) değerlendirildi.
- Seçilen paket: **netcup VPS Lite 2 G12.5s** — 4 vCore (paylaşımlı), 8 GB RAM, 160 GB SSD, trafik dahil, snapshot ve uzaktan konsol; KDV dahil ayda €9,50'den, 3 aylık sözleşme.
- OVH VPS-2 ile aynı sınıfta, fiyatı benzer; netcup Almanya'da ve snapshot ücretsiz.
- Kalabalıklaşınca geçiş yolu: ayrılmış çekirdekli **RS 1000 G12.5** (AMD EPYC 9645, 4 çekirdek, 8 GB DDR5).
- Yasal ve teknik gerekçeler (Avrupa, tek dosyalık kurulum, taşınabilirlik) değişmedi.

## Güncelleme 2 (2026-12-18): netcup'tan vazgeçildi, OVHcloud VPS-2'de kalındı
Proje sahibi netcup'ın arayüzünü beğenmedi ("güven vermedi"); Lite paket ayrıca 3 ayı peşin istiyordu. Karar **OVHcloud VPS-2** (Avrupa) olarak kaldı.
Yedek seçenek: Hetzner CPX22 (en iyi panel, ama 4 GB RAM ve iki kat fiyat).

## Son karar (2026-12-18): Hetzner Cloud CX23
Proje sahibi: "Hetzner'den şaşmıyorum, CX23 paketini alıyorum." Değerlendirilen diğer firmalar (OVH, netcup, Contabo, UpCloud, Hostinger, DigitalOcean, Vultr, Türkiye VDS) bu dosyanın önceki bölümlerinde ve görüşme notunda.
- Paket: **CX23** — 2 vCPU (paylaşımlı), 4 GB RAM, 40 GB disk, 20 TB trafik; ayda €5,49 + IPv4 €0,50 (KDV hariç).
- Konum: Nürnberg veya Falkenstein. İşletim sistemi: **Debian 13 (trixie)** (proje sahibinin tercihi). Kurulum betiği Debian ve Ubuntu’yu destekler. SSH anahtarı, Hetzner güvenlik duvarı (22, 80, 443).
- Kapasite artınca: önce CX33'e büyütme (disk büyür, küçülmez); dosyalar için ayrı Volume veya Object Storage.
