# 0049: Lisans

**Durum:** Kabul edildi · **Tarih:** 2026-12-21 · **Sürüm:** 2.0.0'dan sonraki ilk sürüm

## Bağlam

Proje sahibi: "ileride hibe başvurusuna falan başvurabiliriz", "kopyalanmasın ya da sunucuyu
forklamasınlar", seçenekler anlatıldıktan sonra: "sen karar ver nasıl ilerleyelim".

İki istek birbirini tam karşılamıyor:

- Açık kaynak hibeleri (NLnet / NGI Zero gibi) bütün yazılımın OSI'nin tanıdığı bir açık kaynak
  lisansıyla yayımlanmasını şart koşar.
- Açık kaynak lisansları tanım gereği forka izin verir. Forku tamamen yasaklayan lisanslar
  (BUSL, FSL, PolyForm gibi "kaynağı görünür" lisanslar ya da kapalı kod) açık kaynak sayılmaz.

## Karar

En sıkı açık kaynak yolu: fork yapılabilir ama **kapalı kalamaz** ve **Magnup adını taşıyamaz**.

| Bölüm | Lisans | Dosya |
|---|---|---|
| Sunucu (`magnupd`, push, dizin), uygulama (Flutter), çekirdek ve IRC kütüphanesi, panel, site kodu: deponun tamamı, aşağıdakiler hariç | **AGPL-3.0-or-later** | [`LICENSE`](../../LICENSE) |
| Bot ve oyun SDK'ları: `sdk/js`, `sdk/python`, `oyun-sdk` | **MIT** | her klasörde `LICENSE` |
| Protokol belgesi ve belgeler: `protokol/`, `docs/` | **CC BY 4.0** | [`protokol/LICENSE`](../../protokol/LICENSE), [`docs/LICENSE`](../LICENSE) |
| "Magnup" adı ve logosu | Lisansa dahil değil; marka | [`LISANSLAR.md`](../../LISANSLAR.md) |

Neden:

- **AGPL**, birinin sunucuyu değiştirip hizmet olarak çalıştırması dahil her durumda değiştirilmiş
  kaynağın yayımlanmasını ister. Kapalı bir Magnup kopyası çıkamaz. Uygulama da AGPL: en
  korumacı seçenek, Android, Linux ve web için engel yok.
- **SDK'lar MIT**: bot ve oyun yazanlar kendi kodlarını istedikleri lisansla yayımlayabilsin; SDK
  kodu AGPL olsaydı her bot AGPL olmak zorunda kalırdı. Protokolün kendisi açık; ağ üzerinden
  konuşan botlar zaten sunucunun lisansına bağlı değil.
- **Belgeler CC BY 4.0**: başkaları protokolü kaynak göstererek uygulayabilsin.
- **Marka**: asıl kopya korumasını ad sağlar. Fork başka bir adla çıkmak zorunda.

## Ek izin (AGPL §7)

Android uygulaması Google'ın kapalı kütüphanelerini kullanıyor: Firebase Cloud Messaging (bildirim)
ve ML Kit (QR tarama, `mobile_scanner` içinde). AGPL ile bunları birleştirmenin hukuki durumunu
netleştirmek için uygulama koduna AGPL'nin 7. bölümüne göre bir **ek izin** eklendi: bu kütüphanelerle
birleştirip dağıtmak serbest; Magnup'un kendi kodu yine AGPL kalır. Metin `LISANSLAR.md`'de.

## Bağımlılıklar

Rust (517 paket) ve Flutter (143 paket) bağımlılıklarının hepsi MIT, Apache-2.0, BSD, ISC, Zlib,
Unicode-3.0, MPL-2.0, CDLA-Permissive-2.0 ya da bunların seçmeli birleşimleri: AGPL-3.0 ile uyumlu.
GPL/LGPL/AGPL'ye zorunlu bağlanan bağımlılık yok (`r-efi` LGPL'yi yalnız seçenek olarak sunuyor).
Liste: [`UCUNCU-TARAF.md`](../UCUNCU-TARAF.md).

## Ağ üzerinden kullanım (AGPL §13)

AGPL, sunucuyu ağ üzerinden kullananlara kaynak kodunun sunulmasını ister. Bunun için:

- `magnupd` yapılandırmasında en üstte `source_url` (varsayılan `https://magnup.com/license#source`);
  `/api/info` bu adresi verir.
- Panelin alt kısmında, web uygulamasında ve masaüstü/Android uygulamasının **Hakkında** bölümünde
  "Kaynak kodu" bağlantısı.
- Sunucuyu değiştirip çalıştıran, `source_url`'yi kendi değiştirilmiş kaynağına çevirmek zorunda.

## Açık kalanlar

- **Kaynak kodunun yayımlanacağı yer** (GitHub, Codeberg …): seçilince `source_url` varsayılanı ve
  site sayfası güncellenir.
- **Telif sahibinin tam adı**: Magnec ve Ümit Altun (karar 0055).
- **Katkı kuralı**: şimdilik DCO ([`CONTRIBUTING.md`](../../CONTRIBUTING.md)). İleride Magnup'u
  ayrıca kapalı/ticari lisansla sunmak ya da iOS mağazası için ek izin vermek istenirse dışarıdan
  katkı almadan önce bir katkı sözleşmesi (CLA) gerekir.
- **Marka tescili** (TÜRKPATENT; Avrupa için EUIPO): proje sahibinin işi.
- Bu karar bir hukukçu görüşü değildir; yayından önce bir hukukçuyla gözden geçirilmeli.
