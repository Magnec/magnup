# Tur 17: Sürüm 3.0.0

Kapsam: [karar 0050](kararlar/0050-surum-3-0-kapsami.md).

| İş | Ne | Kim | Durum |
|---|---|---|---|
| A | IRC CertFP, SASL EXTERNAL, 491 uyarısı | geliştirici (dal `tur17-irc`) | Birleştirildi |
| B, C, D | 4'lü turnuvalar, dama saati ve ön hamle, 101 seçenekleri | geliştirici (dal `tur17-games`) | Birleştirildi |
| E, F, H | Uygulama içi oyun sayfası, kullanıcı adsız passkey, Android ekran sesi | geliştirici (dal `tur17-app`) | Birleştirildi |
| G, I | Lua bot/ÖM olayları, sunucu akıcılığı | geliştirici (dal `tur17-server`) | Birleştirildi |
| J, K | irc.ayna.org, yol haritası, belgeler | ana oturum | Tamam |
| L | Kanaldaki mesajları toplu silme, "Toplu mesaj silme" izni | ana oturum | Tamam |
| — | Birleştirme, bağımsız inceleme, 3.0.0 paketleri | ana oturum | Tamam |

Şema: main 26'da. `tur17-games` → `< 27`, `tur17-server` → `< 28` (gerekirse); bloklar idempotent.
PROTOCOL: games §30, server §31, irc ve app yalnız alt bölüm ekler.

## Bağımsız inceleme (3.0)

Düzeltilenler: toplu silmenin silme sürerken yazılan mesajları da silmesi; kilit bekçisinin her
durumda bırakılması; parçaların kimlik imleciyle ilerlemesi ve aralarda kısa bekleme; toplu silmede
rütbe koruması (yönetici değilse sahibin ve aynı/yüksek rütbedekilerin mesajları kalır); yarıda
kalan silmenin yine duyurulup kaydedilmesi; 200'erli parçalar ve kanal kanal önizleme; Lua
betiklerinin botunun göremediği kanallardan mesaj alması; `ready` hazırlanırken çıkarılan kişiye
kanal bilgisinin gitmesi; 4'lü turnuvada ayrılan kişinin "geldi" sayılması; Android'de sessize
alınmış mikrofonun telefon sesiyle gidebilmesi; uygulama içi oyun sayfasında başka sitelerin
kendiliğinden tarayıcıda açılması (artık yalnız dokununca).

Kalanlar (düşük): `ready` öncesi gelen olaylar (büyük hesaplarda ~250 ms pencere); adsız passkey
sınırları IP'ye göre (vekil sunucu `X-Forwarded-For` iletmeli; GUVENLIK.md). Uygulama Türkçe
yerelleştirmesi eklendi (Flutter'ın kendi metinleri).

## Paketler

3.0.0 paketlendi: sunucu, site (kaynak arşivi ve /license dahil), Linux .deb (WebKitGTK bağımlılığı),
Android. 1.6/2.0 veritabanından 29'a yükseltme denendi (bütünlük denetimi temiz).
