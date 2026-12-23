# 0006: Telemetri şeffaf ve isteğe bağlı

**Durum:** Onay bekliyor
**Tarih:** 2026-12-15

## Bağlam
Proje sahibi hangi sunucuların, hangi domain ve portlarla, kaç kullanıcıyla çalıştığını gösteren bir istatistik paneli istiyor. İlk fikir bu verilerin kimsenin bilmeden toplanmasıydı.

## Öneri
Gizli veri toplama yapılmaz, çünkü:
1. Açık kaynak kodda bulunur ve projenin güvenilirliğini bitirir.
2. KVKK/GDPR açısından risklidir (hukuk danışmanıyla doğrulanmalı).
3. "Kimse tek bir şirkete bağımlı kalmaz" vizyonuyla çelişir.

Aynı veri açık yollarla toplanır:
- **Sunucu dizini:** Yönetici sunucusunu isteğe bağlı olarak "Sunucu keşfet" listesine kaydeder (domain, port, kullanıcı sayısı vb.).
- **Sunucu istatistikleri:** Kurulumda sorulur, yapılandırmadan kapatılabilir, gönderilen veri yönetici panelinde görünür.
- **İstemci istatistikleri:** Sürüm, platform, çökme raporları; ayarlardan kapatılabilir.
- **Push ağ geçidi:** Push gönderen sunucu domainlerini doğal olarak görür; gizlilik politikasında yazılır.

İstemcinin hangi IRC sunucularına bağlandığı toplanmaz.

## Bekleyen
Proje sahibinin bu öneriyi açıkça onaylaması.
