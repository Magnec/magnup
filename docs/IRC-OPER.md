# IRC operatör desteği

Sürüm: 1.6.0 · İstek: proje sahibi ("cliente oper desteği ekler misin /oper komutu çalışmıyor.. kullanıcı eğer oper olursa kullanabileceği komutlar da olsun panelinde")

IRC ağlarında (Magnup sunucularında değil; orada yetkiler roller ve yönetim panelidir).

## Kullanıcı için

- **Giriş:** profil menüsü → **Oper girişi…** (ad + parola; parola gizli yazılır) ya da
  elle `/oper ad parola`. Parolasız giren ağlarda yalnızca `/oper ad` (pencerede parolayı boş
  bırak). Parola sohbet geçmişine ve giriş geçmişine (yukarı ok) yazılmaz.
- Sunucu operatörlüğü onaylayınca (`381` ya da kendi `+o` modumuz) sunucu penceresine
  "Artık IRC operatörüsün" düşer ve profil menüsünde **IRC operatör paneli** çıkar.
- **Panel** (telefonda tam ekran, masaüstünde pencere), dört bölüm:
  - **Kullanıcılar:** KILL, SANICK, SAJOIN, SAPART, CHGHOST, SAMODE
  - **Yasaklar:** G-line, K-line, Z-line, Shun (süre `1h`, `1d`, `7d`, `0` = süresiz;
    kaldırmak için maskenin başına `-`)
  - **Duyurular:** WALLOPS, GLOBOPS
  - **Sunucu:** STATS, LUSERS, MAP, TRACE, REHASH
  Tehlikeli işlemler gönderilmeden önce satırın kendisi gösterilip onay istenir. Cevaplar
  sunucu penceresinde görünür. "Operatörlükten çık" `MODE nick -o` gönderir.
- **Kişi menüsü** (nick'e sağ tık / uzun bas): operatörken "Oper: ağdan at (KILL)",
  "Oper: ağ geneli yasak (G-line, 1 gün)" ve panel kısayolu.
- **Elle yazılabilen komutlar** (sunucuya olduğu gibi gider): `/kill /kline /unkline
  /gline /ungline /zline /unzline /gzline /shun /unshun /dline /undline /eline /qline
  /unqline /spamfilter /tkl /wallops /globops /locops /operwall /rehash /restart /die /sajoin
  /sapart /sanick /samode /satopic /saquit /chghost /chgident /chgname /sethost /setident
  /setname /connect /squit /trace /etrace /stats /links /map /lusers /motd /opermotd /admin
  /info /version /time /who /whowas /userhost /ison /knock /silence /close /userip /testline
  /dccdeny /undccdeny`. Listede olmayan her şey için `/raw`.

Komut adları ve biçimleri UnrealIRCd ve InspIRCd'deki gibidir; ağın sunucu yazılımı bir
komutu bilmiyorsa sunucu "Unknown command" der. Sunucu türüne göre farklılık en çok
yasak kaldırmada olur (UnrealIRCd: `/gline -maske`; InspIRCd: `/gline maske` süresiz).

## Sertifikayla oper (CertFP)

Sürüm 3.0.0. Ağ ayarlarında bir **istemci sertifikası** oluşturup SHA-256 parmak izini ağ
yöneticisine verirsen, yönetici onu oper bloğuna yazar ve sen yalnızca `/oper ad` yazarak
(parolayı boş bırakarak) oper olursun. Sertifika gönderilen bağlantıda uygulama parolasız
`/oper ad`'ı `OPER ad *` olarak gönderir: InspIRCd 3 iki parametre ister; UnrealIRCd, Ergo ve
InspIRCd 4 (`nopassword`) sertifika bloğunda parolayı yok sayar. Solanum ve InspIRCd 3'te parola
sertifikaya ek olarak yine gerekir: `/oper ad parola`.

Reddedilince sunucunun satırının altında Türkçe açıklama çıkar: **491** ("No O-lines for your
host") için sunucudaki oper kaydına eklenmesi gereken adresin (`kullanici@adres`) ve sertifika
parmak izin; **464** için parolanın ya da sertifikanın eşleşmediği. Oper blok örnekleri
(UnrealIRCd, InspIRCd, Ergo, Solanum), NickServ kaydı ve SASL EXTERNAL:
[IRC-SERTIFIKA.md](IRC-SERTIFIKA.md).

## Teknik

- `magnup-core` `parse_input`: `oper` ve yukarıdaki komutlar `Input::Raw` olur.
- `magnup-irc` `Session::prepare_oper`: istemci sertifikası kullanılan bağlantıda tek parametreli
  `OPER`'e `*` ekler; `numeric_hint`: 491/464 açıklamaları (`Event::Error`).
- `magnup-irc` `NetworkState.user_modes`: kendi `MODE`, `221` (RPL_UMODEIS) ve `381`
  (RPL_YOUREOPER) ile güncellenir; `Event::UserModes {modes, oper}` uygulamaya gider
  (`oper` = `+o` ya da `+O`). Bağlantı kopunca sıfırlanır.
- Uygulama: `AccountSession.ircModes / ircOper`, `ui/irc_oper.dart`.
- Web uygulaması IRC'ye bağlanmadığı için bu özellik masaüstü ve Android'de.
