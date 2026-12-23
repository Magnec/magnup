# Tur 24 — 4.2.0: Windows'ta passkey ve TUR-22'den kalan düşük güvenlik notları

Karar 0061 (D.8 ve E'nin ilk maddesi). Proje sahibinin onayıyla.

| İş | Konu | Durum |
|---|---|---|
| D.8 | Windows'ta passkey (Windows Hello): giriş ve ekleme | Yazıldı, Linux'ta denetlendi; CI'da derlenmeli, gerçek Windows'ta denenmeli ([WINDOWS.md](WINDOWS.md) "Passkey (Windows Hello)") |
| E | TUR-22 "Düzeltilmeyen, not edilenler (düşük)" listesinin dört maddesi | Kapatıldı (aşağıda) |

## Windows'ta passkey

Ayrıntılar [WINDOWS.md](WINDOWS.md) "Passkey (Windows Hello)" bölümünde. Kısaca: Windows'un kendi
WebAuthn arayüzü (`webauthn.dll`) C++ çalıştırıcısından, çalışma anında yüklenerek kullanılır;
uygulama, Android ve web'deki gibi, yalnız bağlı olduğu sunucunun alan adı ya da üst alan adı için
passkey ister. Sunucu ve protokol değişmedi.

**Neden eklenti değil:** `passkeys` paketinin Windows parçası (`passkeys_windows` 0.1.6) var ama
çok yeni (istemci verisini SHA-512 ile özetleme hatası Kasım 2026'da, 0.1.6'da düzeltildi) ve
istemci verisindeki kökeni her zaman `https://<rpId>` yapıyor: genel adresi port içeren bir
sunucuda (`https://chat.ornek.org:8443`) sunucunun denetimi tutmaz. Ayrıca bütün `passkeys`
paket ailesini (darwin, doctor…) getirirdi; Android'de yalnız `passkeys_android` kullanıyoruz.
Windows'un WebAuthn arayüzü küçük ve belgeli (Microsoft'un `webauthn.h` başlığı; Chrome ve Firefox
da Windows'ta onu kullanır); kendi köprümüz ~400 satır ve kökeni, alan adı denetimini biz
belirliyoruz.

**Neden çalışma anında yükleme:** `webauthn.dll` Windows 10 sürüm 1903'ten beri var. Bağlanarak
(`webauthn.lib`) kullanılsaydı uygulama daha eski Windows'ta hiç açılmazdı; şimdi orada yalnız
passkey düğmeleri görünmez.

**Güvenlik notu:** Windows, masaüstü uygulamasının hangi alan adı için passkey istediğini
denetlemez (Android'deki `assetlinks.json` denetimi gibi bir şey yok). Bu yüzden alan adı
kuralını uygulama kendisi uygular (`bindPasskeyOptions`, 4.1'deki kural): sunucunun önerdiği
`rpId` bağlı sunucunun adı ya da üst alan adı değilse istek reddedilir. İstemci verisindeki köken
(`origin`) her zaman bağlanılan adrestir (`https://<sunucu>`), sunucunun gönderdiği bir değer
değildir; sunucu onu kendi genel adresiyle karşılaştırır.

## TUR-22'den kalan düşük notlar

1. **Android: kilitli telefonda "Yanıtla" çalışmıyordu.** Bildirimin tek bir anahtarı vardı ve bir
   kez kullanılınca siliniyordu; tam ekran açılış (bildirimin kendisi) onu harcayınca
   "Yanıtla" düğmesi bir şey yapmıyordu. Artık her eylemin (aç, yanıtla, reddet) kendi rastgele
   anahtarı var. "Aç" anahtarı arama çalabildiği sürece (45 sn + 2 dk) tekrar kullanılabilir;
   "Yanıtla" ve "Reddet" bir kez kullanılır ve aramanın bütün anahtarlarını siler. Anahtarlar
   yine aramaya ve süreye bağlı, yalnız uygulamanın kendi `PendingIntent`'lerinde.
   (`IncomingCall.kt`)
2. **Yerel arama bildirimleri yalnız arama numarasıyla ayrılıyordu.** İki sunucu aynı arama
   numarasını kullanabilir. Bildirim kimliği, anahtarlar ve `PendingIntent` istek kodları artık
   hesap + arama numarasından türetilir; `call_end` yalnız aynı hesabın bildirimini kaldırır
   (önceki "sahip" kaydı gereksizleşti). Bildirimden açılan arama, push'un imzası hesabı
   söylemiyorsa (bağlantı üstünden gelen arama), bildirimin gösterildiği hesaba gider; bu bilgi
   yalnız uygulamanın anahtarla denetlenmiş kendi niyetinden gelir, push verisinden değil.
   (`IncomingCall.kt`, `MainActivity.kt`, `AppEngine.kt`, `mobile.dart`, `magnup_ops.dart`)
3. **"Şimdi yedekle" aynı anda çok kez çağrılınca 10 sınırı aşılabiliyordu.** Sayım ile yeni
   yedeğin yazılması artık tek bir kilidin altında (`make_manual`); aynı saniyede alınan
   yedeklerin adları da çakışmaz (önceden milisaniyenin son üç hanesi ekleniyordu, çok düşük
   olasılıkla üzerine yazabilirdi). Test: 16 eşzamanlı istekte tam 10 yedek.
   (`admin_backup.rs`, `panel_backups_manual_limit_holds_under_concurrency`)
4. **Açık kayıtlı sunucuda e-posta görevleri birikebiliyordu.** Her kod e-postası ~30 dakikaya
   kadar yeniden denenen bir görev. Artık bir sunucuda aynı anda en çok 200 görev yeniden
   denenebilir; üstündekiler bir kez denenir (kod yine kayıtta). (`mail.rs`
   `MAX_MAIL_TASKS`, test `code_mail_retries_are_capped`)

## Denetimler

Sonuçlar teslim notunda; Windows'a özgü olanlar yalnız CI'da ve gerçek Windows'ta denenebilir.
