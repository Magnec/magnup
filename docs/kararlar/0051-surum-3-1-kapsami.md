# 0051: Sürüm 3.1 kapsamı: Yakındakiler, telsiz kanalı, sunucu klasörleri

**Durum:** Kabul edildi · **Tarih:** 2026-12-21 · **Sürüm:** 3.1.0

## Bağlam

Proje sahibi, "başka hiçbir yerde olmayan" özellik fikirlerinden: "Afet modu değil de başka bir isim
bulalım, yapalım; telsiz kanalı özelliğini de yapalım, kanalı açarken soralım. Bir de Discord'daki gibi
uygulamada ve webde sunucuların yerlerini fare ile değiştirelim, grup yapalım, isimlendirelim."

## A. Yakındakiler (internetsiz yakın mesajlaşma) + Güvendeyim

| Soru | Karar |
|---|---|
| Ad | **Yakındakiler** |
| Yollar | Aynı Wi-Fi ağı (Android, Linux), Bluetooth (Android), Wi-Fi Direct (Android), **elden ele taşıma** (store-and-forward: bir telefon mesajı alır, başkasına yaklaşınca iletir, internet gelince sunucuya ulaştırır) |
| Kiminle | **Aynı Magnup sunucusundakiler**: kişiler sunucudaki hesaplarıyla tanınır, mesajlar hesap anahtarıyla imzalı (sahte kimlik yok) |
| Güvendeyim | Birlikte: sunucuda yoklama (sahip/yetkili başlatır) ve internetsiz modda tek dokunuşla "Güvendeyim / Yardım lazım" |

Kısıt: Google'ın kapalı Nearby Connections kütüphanesi kullanılmaz (F-Droid hedefi, karar 0049);
Android'in kendi Bluetooth, Wi-Fi Direct ve ağ keşfi (NSD/mDNS) API'leri kullanılır. Web uygulaması
tarayıcı sınırı yüzünden katılamaz.

## B. Telsiz kanalı

| Soru | Karar |
|---|---|
| Nasıl açılır | Kanal oluştururken türü sorulur: metin / sesli oda / **telsiz** |
| Kim konuşur | Rol ayarıyla (varsayılan: kanalı gören herkes; kanal izinleriyle sınırlanır) |
| Saklama | Sesler **24 saat** sonra silinir; kanal ayarından 1 saat–7 gün ya da süresiz |
| Arka plan | Uygulama arka plandayken de çalar (Android: kalıcı bildirim) |
| Konuşma sırası | **Bir anda tek kişi** konuşur; biri konuşurken diğerlerinin düğmesi kilitli |

## C. Sunucu listesi: sıralama ve klasörler

- Sürükle-bırak sıralama; bir sunucuyu ötekinin üstüne bırakınca **klasör** olur.
- Klasör adı ve rengi; daralt/aç; daraltılmışken okunmamış sayısı üstünde.
- **IRC ağları da aynı listede**, Magnup sunucularıyla karışık sıralanır, aynı klasöre girebilir.
- Düzen **her cihazda ayrı** saklanır (şimdilik; sunucular birbirinden bağımsız, eşitleyecek merkez yok).
- Uygulamada ve web uygulamasında.

## Ek kararlar

| Soru | Karar |
|---|---|
| Telsizde ses neden kaydediliyor? (proje sahibi kayıt beklemiyordu) | Konuşma kısa ses kaydı olarak gider (canlı akış telefonda ağır ve kırılgan). Proje sahibi "önerin ile devam edelim" dedi: varsayılan saklama **5 dakika** (yalnız o an kanalda olanlar duyar, gerçek telsiz gibi); 1 saat–7 gün ya da süresiz kanal ayarı. Hiç kaydedilmeyen canlı akış ileride ayrıca yapılabilir. |
| 101'de göstergeyi gösterme | Öneriyle devam: ilk elinde göstergenin eşini gösterene **−101** (101'de düşük puan iyi) |
| Eski 2.0.0 paketleri | Silindi |
