# 0058 — Windows istemcisi (Microsoft Store), macOS sonra

Tarih: 2026-12-23 · Karar veren: proje sahibi

- **Windows uygulaması Microsoft Store üzerinden dağıtılacak.** Store şirket hesabı (Magnec adına)
  ücretsiz; paketi (MSIX) Store imzalar, SmartScreen uyarısı çıkmaz, güncellemeler Store'dan gelir.
  Siteden indirilen ayrı, imzalı bir kurulum dosyası şimdilik yok (kod imzalama sertifikası
  gerekirdi; Microsoft'un bulut imzalama hizmeti Türk şirketlerine kapalı).
- **macOS sonraya bırakıldı** (Apple Developer Program, Developer ID, notarization gerekecek).
- Proje sahibinden beklenenler: Magnec adına Microsoft Store (Partner Center) şirket hesabı;
  uygulama adının ("Magnup") Store'da ayrılması; Partner Center'ın verdiği paket kimlik bilgileri
  (Package/Identity/Name, Publisher, PublisherDisplayName) — bunlar gizli değildir.
- Derlemenin nerede yapılacağı (GitHub Actions ya da kendi Windows bilgisayarı) ayrıca kararlaştırılacak.

## Ek (2026-12-23)

- **Derleme: GitHub Actions** (Magnec/magnup deposunda Windows makinesi Store paketini üretir).
  Bunun için kodun depoya gönderilmesi gerekiyor; gönderim yöntemi ayrıca sorulacak.
- **Bildirimler:** pencere kapatılınca uygulama **sistem tepsisinde** çalışmaya devam eder;
  ayrıca uygulama tamamen kapalıyken **Microsoft bildirim servisi (WNS)** ile bildirim ve arama
  gelir (Partner Center'da WNS kimlik bilgileri gerekir; bunlar yalnız push ağ geçidinde durur).
- Sürüm 4.2.0.
