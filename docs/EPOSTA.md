# E-posta (doğrulama ve parola sıfırlama kodları)

Magnup sunucusu (`magnupd`) iki tür e-posta gönderir: yeni hesabın **doğrulama kodu**
(`auth.register`, `auth.resend`) ve **parola sıfırlama kodu** (`auth.reset_request`, panelde
Kullanıcılar → "Parola sıfırlama kodu"). Kodlar 30 dakika geçerlidir.

Gönderme yolları (panel / kurulum ekranı, karar 0035; kod `crates/magnupd/src/mail.rs`):

| Yol | Ne yapar |
|---|---|
| `none` | E-posta yok; kodlar sunucu kaydına yazılır, yönetici hesabı elle doğrular. |
| `direct` | magnupd alıcının posta sunucusunu (MX) bulur ve postayı kendisi teslim eder, DKIM ile imzalar. Kuyruk yok. |
| `postfix` | Yerel Postfix'e (127.0.0.1:25) verilir; Postfix kuyruğa alır ve yeniden dener. DKIM'i magnupd atar. |
| `smtp` | Dış servis (Brevo, Zoho, barındırma firması...): `tls`, `starttls` ya da `none`. |

## 4.1.0: "İlk kayıtta e-posta gitmiyor" sorunu

**Belirti (chat.magnup.com, karar 0057):** yeni kayıtta doğrulama e-postası gelmiyor; yönetici
panelden parola sıfırlama e-postası gönderince o geliyor ve kullanıcı ancak böyle girebiliyor.

**Neden.** Kod e-postası tek bir denemeyle gönderiliyordu ve başarısız olursa yalnızca kayda
yazılıp bırakılıyordu. Alıcı tarafındaki posta sunucularının çoğu, daha önce görmedikleri bir
gönderenden gelen **ilk** postayı geçici olarak geri çevirir (*greylisting*: `451 4.7.1 try again
later`; büyük sağlayıcılar yeni bir IP'ye "421 / 450 sonra dene" de der). Normal bir posta sunucusu
birkaç dakika sonra yeniden dener ve posta gider; magnupd'nin `direct` yolunda kuyruk olmadığı
için ilk kayıt e-postası kayboluyordu. Dakikalar sonra panelden gönderilen sıfırlama e-postası
aynı gönderen–alıcı ikilisinin **ikinci** denemesi olduğu için kabul ediliyordu: belirtinin tam
açıklaması budur. Panelin ayrıca bir "başka yol" kullandığı yoktu; iki yol aynı `Mailer`'ı, aynı
gönderen adresini ve aynı DKIM imzasını kullanıyor.

Yerelde gösterildi: sahte bir greylisting posta sunucusu (ilk denemeye 451, 20 saniye sonrakine
250) ve `smtp` yolu ile kayıt `{"pending": true}` döndü, kayıtta
`ERROR e-posta gönderilemedi (…): transient error (451): 4.7.1 Greylisted…` çıktı ve e-posta hiç
gitmedi; aynı adrese 30 saniye sonra gönderilen sıfırlama kodu teslim edildi.

İncelenen diğer olasılıklar ve sonuçları:

- *İstemcinin bağlantıyı hemen kapatması kaydı iptal ediyor mu?* Hayır: WebSocket döngüsü isteği
  sonuna kadar işler (`tokio::select!` dalının gövdesi iptal edilmez); denendi, posta gitti.
  Panelin HTTP isteği ise istemci vazgeçince iptal edilebiliyordu; artık o da etkilenmez (aşağıda).
- *Uygulama kod ekranını göstermiyor mu?* Hayır: `pending` gelince doğrulama ekranına geçiyor; ama
  yanıt 30 saniyeden uzun sürerse (yavaş bir MX, üç sunucu × 25 sn) uygulama "timeout" gösterip
  kayıt ekranında kalıyordu. Artık yanıt en çok ~8 saniye bekler.
- *Kişi kodu girmeden sonra e-posta adresiyle giriş yapmaya çalışırsa?* Sunucu `unverified`
  der; uygulama `auth.resend` ile yeni kod ister ve doğrulama ekranına geçer, ama ikisine de
  yazılan şeyi (adresi) gönderir. Sunucu bu iki yöntemde yalnız kullanıcı adını tanıyordu:
  kod hiç gönderilmiyor, girilen kod da "yanlış" sayılıyordu (bağımsız inceleme, 4.1).
  Düzeltildi: `auth.resend` ve `auth.verify` e-posta adresini de kabul eder (4.0 uygulamaları
  da yararlanır). Test: `review41_unverified_login_by_email_gets_a_code`.
- *4.1'deki kod sınırları (`mail_code_blocked`) ilk kodu engelliyor mu?* Hayır: yalnız yanlış kod
  denemelerini sayar; kayıt yolunda kullanılmaz.
- *Dil / şablon hatası?* Hayır: iki dil de aynı şablonu kullanır, hata olmuyor.
- *4.1'de `direct` yolunun yalnız genel adreslere gitmesi:* doğru, ama ilk denenen adres IPv6 ise
  ve sunucunun IPv6 yolu yoksa o MX hiç denenmemiş sayılıyordu. Düzeltildi (aşağıda).

## Düzeltme

1. **Kod e-postaları kendi görevinde gönderilir** (`mail::send_code`, `tokio::spawn`): kayıt,
   "yeniden gönder", parola sıfırlama ve panelin sıfırlama kodu. İsteği bitiren hiçbir şey
   (kapanan bağlantı, vazgeçilen HTTP isteği, uygulamanın zaman aşımı) e-postayı durdurmaz.
2. **Geçici hatada yeniden deneme:** 4xx yanıtı, zaman aşımı ya da ulaşılamayan sunucu → 1, 3, 6
   ve 10 dakika sonra yeniden (toplam ~20 dakika, kod 30 dakika geçerli). Her denemeden önce kodun
   hâlâ bekleyen kod olduğuna bakılır: kullanıldıysa, yenisi istendiyse ya da süresi dolduysa
   eski kod yeniden gönderilmez. 5xx (kalıcı ret, ör. "böyle bir kullanıcı yok") yeniden
   denenmez. Her deneme en çok 150 saniye sürer. Ayarlar bu arada düzeltilirse sonraki deneme
   yeni ayarla yapılır.
3. **Doğrudan teslimde (`direct`)** bir MX'in bütün adresleri denenir, önce IPv4; şifreleme
   sunulduğunda kullanılır, sertifikası doğrulanamayan bir posta sunucusuna da şifreli gönderilir
   (Postfix'in varsayılanı gibi; MX sertifikaları çoğu zaman adlarına uymaz). Kalıcı ret gelince
   aynı alan adının diğer sunucuları denenmez.
4. **Görünür hatalar:** her başarısız deneme `ERROR` düzeyinde nedeniyle (ve yöneticinin elle
   iletebilmesi için kodla) kayda yazılır; başarılı gönderim `INFO`. Panelin e-posta durumu
   (`Mailer.status`: genel bakıştaki "son gönderim başarısız" ve uyarı) son denemeyi gösterir.
5. **Kullanıcıya bilgi:** yanıt ilk denemenin sonucunu en çok 8 saniye bekler. Geri çevrildiyse
   kayıt ve "yeniden gönder" yanıtına `"mail": "retrying"` (uygulama: "birkaç dakika içinde
   yeniden gönderilecek, spam klasörüne de bakın"), kalıcı hata ise `"mail": "failed"`
   (uygulama: "kod e-postası gönderilemedi, sunucu yöneticisine başvurun") eklenir. Yavaş ama
   çalışan bir sunucuda alan eklenmez, posta arkada gider. `auth.reset_request` hiçbir şey
   eklemez ve beklemez (adresin bir hesaba ait olup olmadığını söylememek için). Panelin
   sıfırlama yanıtında `delivery` (`sent` / `retrying` / `failed` / `log` / `null`) var; panel
   buna göre uyarır.

Testler: `crates/magnupd/tests/server.rs` → `register_mail_arrives_after_disconnect_and_greylisting`,
`resend_and_reset_mails_arrive` (sahte SMTP sunucusuyla: hemen kapanan bağlantı, yavaş sunucu,
greylisting, yenilenen kod, yarıda kesilen panel isteği, kalıcı ret);
`crates/magnupd/src/mail.rs` → `direct_delivery_addresses_and_refusals`.

## Üretimde neye bakılır

```sh
journalctl -u magnupd --since "1 hour ago" | grep -i e-posta
```

| Satır | Anlamı |
|---|---|
| `INFO e-posta gönderildi (adres): verify kodu, 1. deneme` | Alıcının sunucusu postayı aldı. Gelmediyse spam klasörü / SPF, DKIM, DMARC kayıtları. |
| `ERROR e-posta gönderilemedi (adres, 1. deneme): … 451 … — 60 sn sonra yeniden denenecek` | Geçici ret (greylisting vb.); ardından `2. deneme` satırı gelmeli. |
| `ERROR e-posta gönderilemedi (adres, N. deneme, vazgeçildi): …` | Kalıcı ret ya da 5 deneme bitti. Nedeni satırda; kod da satırda (elle iletilebilir). |
| `INFO e-posta yeniden denenmeyecek (adres): …` | Kod bu arada kullanıldı, yenilendi ya da süresi doldu. |
| `WARN e-posta ayarlı değil — …` | Yol `none`: kodlar yalnız kayıtta. |
| `ERROR e-posta ayarı kullanılamadı (…)` | Açılışta ayar okunamadı (ör. DKIM anahtarı); kodlar kayda yazılıyor. |

Sık görülen nedenler: `direct` yolunda 25 portunun bulut sağlayıcısınca kapalı olması (kurulum
ekranı gösterir), sunucu IP'sinin ters DNS (PTR) kaydının olmaması, SPF/DKIM kaydının eksik
olması (Gmail "550 5.7.26/5.7.1" ile reddeder). Teslimin garantili olması isteniyorsa `postfix`
ya da `smtp` yolu kuyruk ve uzun süreli yeniden deneme sağlar.

## Mailin görünüşü (5.3)

Panelde **E-posta → E-posta tasarımı**: Meraklı maskot, Gece ya da Sohbet. Örnek mailin türünü ve genişliğini
seçip bakın, **Bu tasarımı kullan** deyin; sonraki mailler öyle gider. Her yönetici seçebilir, denetim kaydına
yazılır. Altındaki deneme maili seçili tasarımla gider.

- Her mail iki biçimde gider: düz yazı ve HTML. İkisi aynı şeyi söyler. Resimler mailin içindedir (üç tasarımda da
  400 KB'nin altında), hiçbir şey uzaktan yüklenmez, okuma izlenmez.
- Sunucunun adı Magnup değilse mailde sunucunun kendi logosu (Marka sayfası) ve adı görünür.
- Masaüstü Outlook'un eski sürümleri yuvarlak köşeleri düz çizer; yazılar ve düğmeler aynı kalır.
- Kod: `crates/magnupd/src/letters.rs`; görseller `crates/magnupd/web/mail/`. Testler: aynı dosyada,
  `crates/magnupd/tests/accounts.rs`, `tools/e2e/panel_mail_users.py`.
