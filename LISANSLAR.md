# Lisanslar · Licenses

Magnup özgür yazılımdır. Karar ve gerekçe: [`docs/kararlar/0049-lisans.md`](docs/kararlar/0049-lisans.md).
Magnup is free software. Decision and reasons: [`docs/kararlar/0049-lisans.md`](docs/kararlar/0049-lisans.md).

Telif hakkı / Copyright (C) 2026 Magnec ve Ümit Altun / Magnec and Ümit Altun ([`AUTHORS`](AUTHORS)).

| Ne / What | Lisans / License | Metin / Text |
|---|---|---|
| Deponun tamamı (sunucu, uygulama, çekirdek, panel, site kodu), aşağıdakiler hariç · Everything in this repository except the parts below | **AGPL-3.0-or-later** | [`LICENSE`](LICENSE) |
| Bot ve oyun SDK'ları · Bot and game SDKs: `sdk/js`, `sdk/python`, `oyun-sdk` | **MIT** | `sdk/js/LICENSE`, `sdk/python/LICENSE`, `oyun-sdk/LICENSE` |
| Protokol ve belgeler · Protocol and documentation: `protokol/`, `docs/` | **CC BY 4.0** | [`protokol/LICENSE`](protokol/LICENSE), [`docs/LICENSE`](docs/LICENSE) |
| Yazı tipleri · Fonts (Manrope, Inter, JetBrains Mono; MagnupGlyphs) | SIL OFL 1.1; Bitstream Vera | `app/assets/fonts/*-OFL.txt`, `site/fonts/*-OFL.txt`, `app/assets/fonts/MagnupGlyphs-LICENSE.txt` |
| Satranç taşları · Chess pieces (cburnett) | BSD | [`app/assets/chess/LICENSE.txt`](app/assets/chess/LICENSE.txt) |
| `third_party/str0m`: str0m 0.11.1'in değiştirilmiş kopyası (RED ses biçimi) · a modified copy of str0m 0.11.1 (RED audio) | **MIT OR Apache-2.0** | [`third_party/str0m/LICENSE-MIT.txt`](third_party/str0m/LICENSE-MIT.txt) |
| Bağımlılıklar · Dependencies | kendi lisansları · their own licenses | [`docs/UCUNCU-TARAF.md`](docs/UCUNCU-TARAF.md) |

## Ne anlama geliyor

- Magnup'u kullanabilir, inceleyebilir, değiştirebilir ve dağıtabilirsiniz.
- Değiştirilmiş bir sürümü dağıtırsanız **ya da ağ üzerinden hizmet olarak çalıştırırsanız**
  (örneğin kendi sohbet sunucunuz), değiştirilmiş kaynak kodunu aynı lisansla kullanıcılarınıza
  sunmak zorundasınız (AGPL §13). `magnupd` için yapılandırmanın en üstündeki `source_url`
  değerini kendi kaynağınıza çevirin; panel ve uygulamalar "Kaynak kodu" bağlantısını oradan alır.
- Bot ve oyunlarınız ağ üzerinden konuşur ve SDK'lar MIT'dir: kendi kodunuzu istediğiniz lisansla,
  kapalı bile yayımlayabilirsiniz.

## Marka · Trademark

"Magnup" adı ve logosu **Magnec'in tescilli markasıdır; tüm hakları saklıdır.** Marka bu lisansların
kapsamında **değildir**; lisanslar yalnızca kodu, SDK'ları ve belgeleri kapsar. Değiştirilmiş bir sürümü başka bir adla
ve başka bir logoyla yayımlayın. Değiştirilmemiş Magnup'u dağıtırken ya da "Magnup ile uyumlu"
demek için adı kullanabilirsiniz. Protokolün adı **`magnup/1`** (Magnup Protokolü) açıktır: protokolü
uygulayan herkes yazılımının "Magnup protokolüyle uyumlu" olduğunu söyleyebilir ve `magnup/1`
tanımlayıcısını kullanabilir; bu, Magnup adını ürün adı ya da logo olarak kullanma izni vermez.

The name "Magnup" and its logo are **registered trademarks of Magnec; all rights reserved.** The
trademark is **not** covered by these licenses, which cover only the code, the SDKs and the documentation. Publish modified versions under
another name and logo. You may use the name to distribute unmodified Magnup or to say a product is
"compatible with Magnup". The protocol name **`magnup/1`** (the Magnup Protocol) is open: anyone who
implements the protocol may say their software is "compatible with the Magnup protocol" and use the
`magnup/1` identifier; this does not grant use of the Magnup name as a product name or logo.

## Ek izin · Additional permission (AGPL-3.0 section 7)

Android uygulaması Google'ın kapalı kaynak kütüphanelerini kullanır (bildirim için Firebase Cloud
Messaging, QR tarama için ML Kit). Bunlarla birleştirmeye aşağıdaki ek izinle açıkça izin verilir;
Magnup'un kendi kodu yine AGPL'dir.

> Additional permission under GNU AGPL version 3 section 7
>
> If you modify this Program, or any covered work, by linking or combining it with Google Play
> services, Firebase Cloud Messaging or Google ML Kit (or modified versions of those libraries),
> containing parts covered by the terms of their respective licenses, the licensors of this Program
> grant you additional permission to convey the resulting work. Corresponding Source for a
> non-source form of such a combination shall not include the source code for the parts of those
> libraries used as well as that of the covered work.
