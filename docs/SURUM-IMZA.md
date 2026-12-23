# Sürüm imzası (4.1)

Karar: [0057](kararlar/0057-surum-4-1-0.md) (güvenlik raporunun "ilkel" maddesi) · İlgili:
[0048](kararlar/0048-surum-2-0-kapsami.md) (masaüstü güncellemeleri), [ANDROID.md](ANDROID.md)
(APK imzası ayrı ve değişmedi)

## Neden

Linux uygulaması `magnup.com/download/versions.json`'u okuyup yeni `.deb`'i indirir ve
parola penceresiyle (pkexec) **root olarak** kurar. 4.0'a kadar tek denetim, aynı sunucudan
gelen SHA-256 idi: magnup.com'u (ya da depolamasını) ele geçiren biri hem dosyayı hem
özetini değiştirip güncellemeyi kabul eden her bilgisayarda root olurdu.

4.1'den itibaren her sürüm dosyasının yanında bir **Ed25519 imzası** (`DOSYA.sig`) bulunur.
İmzayı yalnızca proje sahibinin bilgisayarındaki gizli anahtar atabilir; açık anahtar
uygulamanın içine gömülüdür. Güncelleyici:

- içinde açık anahtar yoksa (anahtarsız derleme) hiçbir şeyi kendisi kurmaz, indirme
  sayfasını (`https://magnup.com/#download`) açar;
- açık anahtar varsa `.deb`'i ve `.deb.sig`'i indirir; SHA-256 **ve** imza tutmazsa ya da
  `.sig` yoksa dosyayı siler, kurmaz.

`magnup-update.sh` de açık anahtarı biliyorsa sunucu, site, Android paketlerinin ve
`.deb`'in imzasını denetler; imzasız ya da bozuk imzalı paketi kurmaz.

## Biçim

- Algoritma: Ed25519 (RFC 8032), mesaj dosyanın kendisi (ön özet yok).
- `DOSYA.sig`: ham 64 bayt imza (`openssl pkeyutl -sign -rawin` çıktısı). Uygulama base64
  metni de kabul eder.
- Açık anahtar: ham 32 bayt, base64 (44 karakter). Uygulamaya
  `--dart-define=MAGNUP_RELEASE_PUBKEY=...` ile girer.
- Gereken araç yalnızca `openssl` (3.x).

## 1. Anahtarı bir kez oluşturmak (proje sahibi)

Kendi bilgisayarında, depo klasörünün içinden:

```sh
tools/create-signing-key.sh               # ~/.magnup/signing/magnup-release.pem
```

Betik:

- gizli anahtarı `~/.magnup/signing/magnup-release.pem` dosyasına yazar (izin 0600, klasör 0700);
  var olan anahtarın üzerine yazmaz; bir git deposunun içine yazmayı reddeder; eski sürümlerin
  oluşturduğu `~/.magnup/imza/magnup-surum.pem` varsa ikinci bir anahtar üretmez, onu kullanmanı söyler;
- açık anahtarı ekrana ve `magnup-release.pem.pub` dosyasına yazar.

Sonra:

1. Açık anahtarı depoya koy ve commit'le: `cp ~/.magnup/signing/magnup-release.pem.pub packaging/release.pub`.
   (Açık anahtar gizli değildir; build.sh bunu okuyup uygulamaya gömer. Eski ad
   `packaging/surum-imza.pub` da okunur.)
2. Aynı dosyayı `magnup-update.sh` için kopyala: `cp ~/.magnup/signing/magnup-release.pem.pub ~/.magnup/release.pub`
   (eski ad `~/.magnup/imza.pub` da okunur).
3. Gizli anahtarı yedekle: şifreli bir USB bellek ya da parola yöneticisi. **Asla** depoya,
   e-postaya, sohbete, sunucuya ya da derlemeyi yapan bulut ortamına koyma.

Anahtar kaybolursa: yeni anahtar oluşturulur, `packaging/release.pub` değiştirilir; eski
uygulamalar yeni imzayı tanımaz, kullanıcılar bir kez elle (indirme sayfasından) günceller.
Anahtar çalınırsa aynısı yapılır ve duyurulur.

## 2. Her sürümde

İki yol var; ikisinde de gizli anahtarın yolu `MAGNUP_SIGN_KEY` ortam değişkenindedir.

**a) Derlemeyi kendi bilgisayarında yapıyorsan**

```sh
export MAGNUP_SIGN_KEY=~/.magnup/signing/magnup-release.pem
./build.sh             # .deb'i açık anahtarla derler, dist/…deb.sig yazar
./package-server.sh    # magnup_server-…tar.gz.sig
./package-android.sh   # magnup_client-…-android.tar.gz.sig
./package-site.sh      # www/download/ içindeki her dosyaya .sig, magnup_site-…tar.gz.sig
```

`build.sh`, gizli anahtarın açık yarısı `packaging/release.pub` ile eşleşmiyorsa durur.

**b) Derleme başka yerde (ör. bulut) yapılıyorsa**

Derleme ortamına gizli anahtar verilmez. `packaging/release.pub` depoda olduğu için
`.deb` yine açık anahtarla derlenir; paketler imzasız gelir. İmzayı kendi bilgisayarında
`magnup-update.sh` atar:

```sh
MAGNUP_SIGN_KEY=~/.magnup/signing/magnup-release.pem ./magnup-update.sh
```

Betik, `.sha256`'sı tutan ama `.sig`'i olmayan her paketi önce imzalar (derleme çıktısı
sana ulaşana kadar değişmediğini `.sha256` ve indirdiğin yer gösterir; imzayla bunu sen
onaylamış olursun). Site paketini açtığında `www/download/` içindeki her dosyayı (sonradan
eklenen imzalı APK'lar dahil) imzalar, sonra sunucuya yükler. `MAGNUP_SIGN_KEY` verilmezse
ve `~/.magnup/release.pub` (ya da eski adıyla `~/.magnup/imza.pub`) varsa imzasız paketi kurmaz.

Tek dosya imzalamak ya da açık anahtarı görmek için:

```sh
MAGNUP_SIGN_KEY=… tools/sign-release.sh DOSYA...
MAGNUP_SIGN_KEY=… tools/sign-release.sh --pub
```

`MAGNUP_SIGN_KEY` yokken paketleme betikleri yalnızca uyarır (geliştirme derlemesi);
`MAGNUP_SIGN_REQUIRED=1` verilirse imzasız paketlemeyi reddeder.

## 3. Sunucuda

`install-site.sh` `.sig` dosyalarını `/download/` içine koyar, `versions.json` listesine de
yazar; pakette olmayan eski `.sig` dosyalarını siler. Güncelleyici imzayı
`https://magnup.com/download/DOSYA.sig` adresinden alır.

## Sınırlar

- 4.0 ve öncesi uygulamalar imzayı bilmez; 4.1'e geçişleri hâlâ yalnız SHA-256'ya dayanır.
- Anahtarsız derlenmiş 4.1 (ör. geliştirici derlemesi) güncellemeyi kendisi kurmaz.
- Sürüm geri alma: eski ama geçerli imzalı bir `.deb` ancak `versions.json` yeni sürüm
  söylerse sunulur ve sürüm adı dosya adında olmalıdır; imza sürüm numarasını ayrıca
  bağlamaz.
