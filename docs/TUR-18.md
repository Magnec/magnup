# Tur 18: Sürüm 3.1.0

Kapsam: [karar 0051](kararlar/0051-surum-3-1-kapsami.md).

| İş | Ne | Kim | Durum |
|---|---|---|---|
| A | Yakındakiler (Wi-Fi, Bluetooth, Wi-Fi Direct, elden ele) + Güvendeyim | geliştirici (dal `tur18-nearby`) | Birleştirildi |
| B | Telsiz kanalı | geliştirici (dal `tur18-ptt`) | Birleştirildi (varsayılan 5 dakika) |
| C | Sunucu listesinde sıralama ve klasörler | geliştirici (dal `tur18-folders`) | Birleştirildi (canlı web denemesi birleştirmede) |
| — | Birleştirme, inceleme, 3.1.0 paketleri | ana oturum | Tamam |

Şema: main 29'da. `tur18-nearby` → `< 30`, `tur18-ptt` → `< 31`; bloklar idempotent.
PROTOCOL: nearby §32, ptt §33.

## Bağımsız inceleme (3.1)

Düzeltilenler (birleştirildi): Yakındakiler'de `ids` çerçeveleriyle bellek şişirme; Android'de
başarısız Bluetooth bağlantısında dosya tanıtıcısı sızıntısı; `#yakındakiler` kanalından yasaklı
birinin başkası üzerinden yazabilmesi; telsizde konuşma sırası olaylarının ters sırayla gidebilmesi;
telefondaki mesaj deposunun her öğeyi ayrı işlemle yazması (takılma).

Kalanlar (dal `tur18-fix`, sürüyor): Yakındakiler el sıkışmasının sertifika tekrarına açık olması
(meydan okuma-cevap), isimlerin bağlanan herkese gitmesi, çevrim dışı yüklemeyle hız sınırlarının
aşılması, çift bağlantı yarışı, doğrulanmamış hesaplara sertifika, takılan yüklemeler, telsizde ses
odağı ve iki küçük metin/silme hatası.

Kalanlar da düzeltildi ve birleştirildi (dal `tur18-fix`): Yakındakiler el sıkışması v2 (her
bağlantıda tek kullanımlık sayıyla kimlik ispatı; isimler yalnız sunucu üyeliğini ispatlayana;
işarette sunucu kimliği yerine günlük etiket), yüklemede doğrulama/susturma/yavaş mod/kişi başı
sınır, belirlenimci çift bağlantı kuralı, doğrulanmamış hesaba sertifika yok, takılan yüklemelerde
geri çekilme, telsizde ses odağı, doğru mesajlar, yalnız telsiz seslerine süre damgası, Bluetooth
taramasında sıklık sınırı.

## Paketler

3.1.0 paketlendi. 1.6 veritabanından 31'e yükseltme denendi (bütünlük denetimi temiz).
