# 0039: Tur 8 kapsamı (web, Android, topluluk sunucusu, bas-konuş)

**Durum:** Kabul edildi

**Tarih:** 18.12.2026

## Bağlam
0.9.1'den sonra kalan eksikler konuşuldu. Önerilen iki yol vardı: A) yayılma (web istemcisi, Android ve bildirim), B) topluluk sunucusu olgunluğu. Proje sahibi: "a ve b yi yapalım hepsini eksiksiz birde bas konuş lazım bana göre".

## Seçenekler ve cevaplar
- **Web istemcisi:** her sunucuda / magnup.com'da tek / ikisi birden → **ikisi birden**.
- **Android bildirimi:** ağ geçidi + FCM ve UnifiedPush / yalnızca FCM / yalnızca UnifiedPush → **ağ geçidi + FCM ve UnifiedPush**.
- **Bas-konuş:** uygulamada + genel kısayol / yalnızca uygulama öndeyken → **uygulamada + genel kısayol**.
- **İzinler:** basit hazır ayarlar / Discord gibi ayrıntılı / basit + özel roller → **Discord gibi ayrıntılı**.
- **Hesap silme:** kullanıcı seçsin, varsayılan anonimleştir / hepsi silinsin / hep anonim → **kullanıcı seçsin, varsayılan anonimleştir**.
- **Android dağıtımı:** Google Play, sitede APK, F-Droid → **Google Play ve sitede APK**.
- **Teslim:** üç ayrı sürüm / web önce / hepsi tek teslimde → **hepsi tek teslimde**.
- **B'nin kapsamı (dar / dar + iki adımlı giriş / geniş):** **geniş B**, "geniş b olsun tek seferde yapalım" (19.12.2026).

## Karar
Ayrıntılar [TUR-8.md](../TUR-8.md) belgesinde. Hedef sürüm 1.0.0.

## Sonuçları
- 0038'deki rol modeli, özel rollerle ve izin tablosuyla genişler. Hazır roller ve kanal yöneticisi yeni modele taşınır (veritabanı v6).
- magnup.com'da iki yeni hizmet: app.magnup.com (web uygulaması) ve push.magnup.com (bildirim ağ geçidi).
- Proje sahibinin açması gerekenler: Firebase projesi, Google Play geliştirici hesabı, imzalama anahtarı, DNS kayıtları.
- Arada kurulabilir sürüm olmayacak; teslim büyük ve uzun sürecek.
