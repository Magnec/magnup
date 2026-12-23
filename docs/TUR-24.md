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

## Bağımsız inceleme (4.2)

4.2 değişikliklerinin (`8af2659..`) bağımsız incelemesi: kanal şifrelemesi (kriptografi, anahtar
dağıtımı, dönem, düz metnin reddi), herkese açık kanallar / gizleme / kaydedilenler / medya,
arama bildirimleri ve push durumu, TURN-TLS, Windows passkey, bağlantı kaydı, şema 34 → 35 → 37.

Düzeltilenler:

1. **Şifreli kanalda eski düz mesaj düzenlenince yeni metin düz kalıyordu.** Şifreleme açılmadan
   önce gönderilmiş bir mesaj `msg.edit` ile (4.1 uygulaması ya da uygulamanın düz düzenleme
   yolu) yeni düz metin alabiliyordu; üyeler kanalı şifreli sanırken metin sunucuda okunur
   kalıyordu. Artık şifreli bir kanalda düz düzenleme reddedilir (`forbidden`,
   `error.e2ee_channel_edit_plain`); kart (embed) düzenlemesi de şifreli mesajlarda ve şifreli
   kanallarda reddedilir. (`api.rs` `plain_edit_allowed`)
2. **Şifreli kanal herkese açılabiliyordu.** `channel.perms.set` yalnız @everyone'ın `deny`
   alanında `VIEW` olup olmadığına bakıyordu; `allow` ve `deny`'de birlikte `VIEW` verilince
   `set_override` izni öne alıp `deny`'den siliyordu ve kanal herkese açık hâle geliyordu
   (herkese açık kanallar 4.2'de herkese kendiliğinden katılır, gönderen anahtarları da onlara
   giderdi). Yalnız kanalın yöneticisi yapabilirdi. Artık @everyone için `VIEW` izni de
   reddedilir. (`api_roles.rs`)
3. **Kanal mesajı başka bir pencerede açılabiliyordu.** Uygulama `e2ee_ch` mesajını, gösterildiği
   kanalın şifreleme kimliğiyle karşılaştırmadan açıyordu; sunucu bir kanalın mesajını başka bir
   kanalda ya da özel konuşmada gösterebilirdi (SIFRELEME.md'deki "sunucu mesajı kanallar arasında
   taşıyamaz" iddiası uygulamada tutmuyordu). Artık `decryptChannel` pencerenin şifreleme
   kimliğini ister; tutmazsa (önbellekte açılmış olsa da) mesaj açılmaz.
   (`e2ee_channels.dart`, `magnup_ops.dart`, test `e2ee_channels_test.dart`)
4. **Kanaldan çıkarılan üye eski şifreli mesajını düzenleyebiliyordu** (yeni şifreli metin,
   diğerlerinde "açılamadı"). Şifreli kanal düzenlemesi artık üyelik ister. (`api_e2ee.rs`)

Testler: `e2ee_channels_flag_rules_plaintext_and_rekey` genişletildi (düz düzenleme, `VIEW`
izni, çıkarılan üyenin düzenlemesi); `e2ee_channels_test.dart` başka pencere ve özel konuşma.
4.1 sunucusunun (`magnup_server-4.1.0`) yaptığı gerçek bir şema 34 veritabanı yeni sunucuyla iki
kez yükseltildi: şema 37, `server_meta.created` ilk hesabın tarihi, tetikleyiciler çalışıyor,
`integrity_check` ve `foreign_key_check` temiz. (Şema 36 hiç kullanılmadı; 37 bloğu bunu
bekliyor.)

Bulgu olmayanlar (bakıldı): anahtar türetme etiketleri, nonce (mesaj anahtarından, tek kullanım),
`ad` ve imza kapsamı belgelerle aynı; imza zincirden önce denetleniyor; dağıtım mesajı gönderenin
sertifikalı cihazıyla olan oturumda açılıp içindeki kanal/gönderen/cihaz/anahtar/dönem sunucunun
satırıyla karşılaştırılıyor; DM içerik anahtarı ile dağıtım mesajı aynı oturumda karışmıyor
(biri JSON değil, durum yalnız içerik doğrulanınca saklanıyor); dönem tetikleyicileri üyelik ve
cihaz silmenin bütün yollarında (yabancı anahtar zincirleri dahil) çalışıyor; webhook, duyuru,
karşılama, zamanlanmış mesaj, anket, iletme, sesli mesaj, bot komutu, Lua ve mağaza botları
şifreli kanala düz metin yazamıyor; `saved.*` ve `media.list` üyelik ister, şifreli mesajları
dışarıda bırakır, kanal kısıtlı bot jetonlarına kapalı; arama bildirimi anahtarları eylem
başına; TURN-TLS yalnız TLS el sıkışmasından sonraki ilk bayta bakıyor, HTTP'yi bozmuyor;
passkey `rpId` kuralı Windows'ta da uygulanıyor, köken bağlanılan adres; bağlantı kaydında
oturum anahtarı ya da parola yok.

## Denetimler

Sonuçlar teslim notunda; Windows'a özgü olanlar yalnız CI'da ve gerçek Windows'ta denenebilir.
