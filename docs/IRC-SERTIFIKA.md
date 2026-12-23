# IRC istemci sertifikası (CertFP)

Sürüm: 3.0.0 · Karar: [0050](kararlar/0050-surum-3-0-kapsami.md) madde A · İlgili: [IRC-OPER.md](IRC-OPER.md)

İstemci sertifikası, IRC ağına parola yazmadan kim olduğunu kanıtlamanın yoludur. Uygulama TLS
bağlantısını kurarken sertifikayı gönderir; sunucu onun **parmak izine** (sertifikanın SHA-256
özeti) bakar. Bu parmak izini bir kez kaydettirdikten sonra:

- **Hesabına sertifikayla girersin** (SASL EXTERNAL): NickServ parolası gerekmez.
- **Parolasız oper olursun**: oper bloğunda parmak izin yazılıysa `/oper ad` yeter.

Yalnız IRC ağları içindir (Magnup sunucularında giriş passkey ve parolayladır). Web uygulaması
IRC'ye bağlanmadığından masaüstü ve Android'de vardır.

## Uygulamada

Ağ ayarları (sunucuya sağ tık / uzun bas → **Sunucuyu düzenle**) → **Gelişmiş** → **İstemci sertifikası**:

| Düğme | Ne yapar |
|---|---|
| **Oluştur** | Yeni bir öz imzalı sertifika üretir (ECDSA P-256, 20 yıl geçerli, adı nick'in) |
| **İçe aktar…** | Var olan sertifikayı ve özel anahtarını PEM olarak yapıştır ya da dosyadan seç. irssi, WeeChat ve HexChat'in tek `.pem` dosyası olduğu gibi olur; ayrı dosyalarsa ikisini de seç |
| **Yenisini oluştur** | Eskisinin yerine yenisi (parmak izi değişir, yeniden kaydettirmen gerekir) |
| **Kaldır** | Sertifikayı ve anahtarını siler |

Sertifika varken **SHA-256** ve **SHA-512** parmak izleri yanlarındaki kopyalama düğmeleriyle
görünür. Değişiklik **Kaydet**'e basınca geçerli olur; bir sonraki bağlanışta kullanılır.

**Hesap girişi (SASL)** seçimi: **Yok**, **Parola** (SASL PLAIN: hesap adı ve parola) ya da
**Sertifika** (SASL EXTERNAL; sertifika yoksa kaydedilmez, önce oluşturman istenir).

- Sertifika **yalnız TLS bağlantıda** gönderilir. TLS kapalıysa ayarlarda ve bağlanırken uyarı çıkar.
- Özel anahtar parolalar gibi **cihazın anahtarlığında** (Linux: Secret Service, Android:
  Keystore) saklanır; hesap dosyasına yalnız sertifikanın herkese açık kısmı yazılır. Anahtarlık
  yoksa anahtar uygulama açık kaldıkça bellekte tutulur ve bu söylenir.
- Parolayla şifrelenmiş anahtarlar desteklenmez; önce şifresini kaldır:
  `openssl pkcs8 -topk8 -nocrypt -in anahtar.pem -out acik.pem`.
- Sertifikayı kendin üretmek istersen:
  `openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 7300 -subj /CN=nick -keyout nick.pem -out nick.pem`
  ve parmak izi: `openssl x509 -in nick.pem -noout -fingerprint -sha256` (iki nokta üst üsteler
  olmadan, küçük harfle yazılır).

## Hesaba kaydetme (NickServ)

Önce sertifikayla bağlan (SASL "Yok" ya da "Parola" iken), sonra parolanla giriş yapmış olarak:

### Atheme (ör. Libera.Chat)

```
/msg NickServ IDENTIFY hesap parola
/msg NickServ CERT ADD
/msg NickServ CERT LIST
```

`CERT ADD` parmak izini bağlı olduğun sertifikadan kendisi alır. Başka bir bağlantıdan eklemek
için sonuna parmak izini yaz: `/msg NickServ CERT ADD 7f36ffbb…`.

### Anope (UnrealIRCd ağlarının çoğu)

```
/msg NickServ IDENTIFY parola
/msg NickServ CERT ADD
/msg NickServ CERT LIST
```

Anope'ta da parmak izi yazılmazsa bağlı olduğun sertifikanınki eklenir (`ns_cert` modülü açık olmalı).

### Ergo

```
/msg NickServ IDENTIFY hesap parola
/msg NickServ CERT ADD 7f36ffbb…
```

Ergo, sertifikayla bağlıyken `REGISTER` edilen hesaba parmak izini kendisi de ekler.

Kaydettikten sonra ağ ayarlarında **Hesap girişi → Sertifika**'yı seç ve yeniden bağlan; sunucu
penceresinde "SASL (EXTERNAL): “hesap” hesabıyla giriş yapıldı." görünür.

### SASL hataları

| Sayı | Uygulamanın söylediği |
|---|---|
| 902 | Hesap kilitli ya da şu an kullanılamıyor |
| 904 | EXTERNAL'da: sertifika bu ağda bir hesaba kayıtlı değil (parmak izin ve `CERT ADD` hatırlatılır); PLAIN'de: hesap adı ya da parola yanlış |
| 905 | Gönderilen giriş bilgisi çok uzun |
| 906 | Giriş yarıda kesildi |
| 907 | Zaten giriş yapılmış (hata değil, bilgi) |
| 908 | Sunucunun desteklediği yöntemler; 904'ün metnine eklenir |

Sunucu `CAP LS 302` ile `sasl=PLAIN,…` listesinde EXTERNAL'ı vermiyorsa, ya da sertifika veya TLS
yoksa uygulama EXTERNAL'ı hiç denemez ve nedenini söyler. Her durumda bağlantı **hesapsız devam
eder**; kesilmez.

## Oper bloğuna ekleme (ağ yöneticisi için)

Kullanıcı SHA-256 parmak izini (ağ ayarlarından kopyalar) yöneticiye verir. Yönetici bloğa ekler
ve yapılandırmayı yeniden yükler (`/rehash` ya da sunucunun kendi komutu). Kullanıcı sonra
`/oper yonetici` yazar.

### UnrealIRCd 6

```
oper yonetici {
    class opers;
    mask *;
    password "7f36ffbb4f3102c5855f1b2c849482f3c13c94bda5d72fce17394bebb11d7ba7" { certfp; };
    operclass netadmin;
    swhois "IRC operatörü";
};
```

Bağlanınca kendiliğinden oper olmak için güvenlik grubu ve `auto-login yes;` da kullanılabilir
(UnrealIRCd 6.0.4+). `/oper yonetici` parolasız çalışır.

### InspIRCd 4

```
<module name="sslinfo">
<oper name="yonetici" type="NetAdmin" host="*@*"
      nopassword="yes" fingerprint="7f36ffbb4f3102c5855f1b2c849482f3c13c94bda5d72fce17394bebb11d7ba7"
      sslonly="yes" autologin="relaxed">
```

`nopassword="yes"` ile parola alanı kullanılmaz; `autologin` bağlanınca oper yapar (isteğe bağlı).
**InspIRCd 3**'te `nopassword` yoktur: parola zorunludur, parmak izi ek bir koşuldur; kullanıcı
`/oper yonetici parola` yazar.

### Ergo

```yaml
opers:
    yonetici:
        class: "server-admin"
        certfp: "7f36ffbb4f3102c5855f1b2c849482f3c13c94bda5d72fce17394bebb11d7ba7"
        # auto: true    # parola yoksa bağlanınca kendiliğinden oper yapar
```

`password` satırı yoksa yalnız sertifika yeter. Ergo yanlış sertifikaya 464 ("Password incorrect")
döner.

### Solanum (Libera.Chat'in sunucusu)

```
operator "yonetici" {
    user = "*@*";
    password = "$2y$…";          # zorunlu
    fingerprint = "7f36ffbb4f3102c5855f1b2c849482f3c13c94bda5d72fce17394bebb11d7ba7";
    flags = encrypted, need_ssl;
    privset = "admin";
};
```

Solanum'da parola **her zaman** gerekir (`OPER ad parola`); parmak izi ek bir koşuldur. Yanlış
sertifikaya 491 döner.

## `/oper` sertifikayla nasıl gönderilir

| Sunucu | Beklediği | Notu |
|---|---|---|
| UnrealIRCd 6 | `OPER ad` (parola alanı varsa yok sayılır) | `certfp` doğrulaması |
| InspIRCd 4 | `OPER ad [parola]` | `nopassword="yes"` ile parola yok sayılır |
| InspIRCd 3 | `OPER ad parola` (iki parametre zorunlu) | parola da gerekir |
| Ergo | `OPER ad [parola]` | parola tanımlı değilse yok sayılır |
| Solanum | `OPER ad parola` (üç parametre zorunlu) | parola da gerekir |

Bu yüzden uygulama, **sertifika gönderilen** bir bağlantıda `/oper ad` (parolasız) yazılınca
`OPER ad *` gönderir: yer tutucu parola, iki parametre isteyen sunucuları geçirir ve parolasız
bloklarda yok sayılır. Sertifika yoksa satır yazıldığı gibi (`OPER ad`) gider. Parola yazılırsa
(`/oper ad parola`) hiçbir şey eklenmez.

## 491 ve 464

- **491 (ERR_NOOPERHOST, "No O-lines for your host"):** sunucu penceresinde sunucunun kendi
  satırının altına: oper kaydı yok; yöneticinin oper bloğuna **adresini** (`kullanici@adres`,
  biliniyorsa yazılır; bilinmiyorsa `/whois nick` önerilir) ya da **sertifika parmak izini**
  (sertifika gönderiliyorsa SHA-256 yazılır) ekleyip yeniden yüklemesi gerektiği. Sertifikan
  yoksa oluşturabileceğin, TLS kapalı olduğu için ya da anahtar bulunamadığı için
  gönderilmediyse bu da söylenir. Görünen adres gizlenmiş (cloak) olabilir; gerçek adres `/whois`
  ile çıkar.
- **464 (ERR_PASSWDMISMATCH):** kayıttan önceyse "Sunucu parolası yanlış ya da eksik". `/oper`'dan
  sonraysa "Oper parolası yanlış"; yer tutucu parola gönderildiyse "sertifikan eşleşmiyor ya da
  kayıt ayrıca parola istiyor (Solanum, InspIRCd 3)" ve parmak izi.

## Teknik

- `magnup-irc::certfp`: `generate` (rcgen, ECDSA P-256, `clientAuth`), `import` (PEM blokları,
  sertifika ile anahtarın eşleştiğini rustls `CertifiedKey` ile denetler), `fingerprints`
  (ring SHA-256/512, küçük harf onaltılık).
- `ServerConfig.client_cert` (PEM, hesap dosyasında) ve `client_key` (`serde(skip)`, bağlanırken
  `Secrets.client_key`'den). `Debug` çıktısı parolaları ve anahtarı göstermez.
- `SaslConfig.mechanism`: `Plain` (öntanımlı, eski hesap dosyaları değişmeden okunur) ya da `External`.
- FFI: `generate_client_cert {name}`, `import_client_cert {cert, key?}`,
  `client_cert_fingerprints {cert}`, `connect {…, client_key}`.
- Uygulama: `ui/irc_cert.dart`, `ServerSettings.saslMode / clientCert`, anahtarlıkta tür `certkey`.
- Testler: `crates/magnup-irc/src/certfp.rs` (üretim, parmak izi, içe aktarma), `tests/certfp.rs`
  (istemci sertifikası isteyen sahte TLS sunucusu: SASL EXTERNAL başarı/904/denenmeme, `OPER ad *`,
  491 ve 464 ipuçları, TLS'siz uyarı, eşleşmeyen anahtar).

### Yerel deneme (gerçek ircd)

`tests/certfp.rs` içindeki `real_ircd` testi (normalde atlanır) yerel bir sunucuyla dener:

```
MAGNUP_TEST_CERT_DIR=/tmp/sertifika cargo test -p magnup-irc --test certfp real_ircd -- --ignored --nocapture
# yazdırılan SHA-256'yı ircd'nin "yonetici" oper bloğuna ekle, sunucuyu başlat
MAGNUP_TEST_CERT_DIR=/tmp/sertifika MAGNUP_TEST_IRCD=127.0.0.1:6697 cargo test -p magnup-irc --test certfp real_ircd -- --ignored --nocapture
```

2026-12-21'de **Ergo 2.16.0** ile geçti: parolasız `/oper` (`OPER yonetici *`), NickServ
`REGISTER` + `CERT ADD`, SASL EXTERNAL girişi ve başka sertifikayla reddedilen `/oper` için ipucu.
UnrealIRCd, InspIRCd ve Solanum davranışları kaynak kodlarından (OPER komutunun parametre sayısı
ve parola denetimi) çıkarıldı.
