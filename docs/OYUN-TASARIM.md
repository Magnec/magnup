# Oyun tasarım dili

Karar: [0044](kararlar/0044-oyunlar-profesyonel.md). Bu belge oyun ekranlarını yapan herkes
(ve her geliştirici) için bağlayıcıdır. Amaç: Türkiye'de insanların bildiği **gerçek masa
hissi** (kahvehane tavlası, çuha okey masası, turnuva satrancı) ile modern bir uygulamanın
**akıcılığı**. Basit kutular, düz renkli üçgenler, sistem yazı tipiyle taş yok.

## 1. Oda ve masa

- **Oda:** ekranın tamamı oyunun sahnesidir. Arka plan koyu, sıcak bir oda: merkezden
  dışa radyal ışık (`#2A1D14` → `#0E0A07`), masanın altında yumuşak, geniş gölge
  (blur 40, %55 siyah). Uygulamanın açık temasında bile oyun odası koyudur (gerçek masa
  ışığı). Üst çubuk ve paneller yarı saydam koyu cam (`#000` %35 + 12 px bulanıklık).
- **Malzemeler** (`game_kit.dart` içinde ortak çizerler):
  - *Ceviz ahşap* (tavla kasası, ıstaka): taban `#5B3A22`, damar çizgileri `#4A2E1A` /
    `#6E4A2E`, üstten açık kenar parlaması, iç kenarda koyu oluk (inset gölge).
  - *Çuha* (okey masası, tavla zemini): `#1F5E3B` → kenarlara `#164A2E`; çok ince gürültü
    dokusu (rastgele noktalar %4 opaklık) ile kumaş hissi.
  - *Fildişi* (okey taşı, tavla beyaz pulu): `#F7F1E3` → `#E6DCC6` dikey degrade, 1 px
    açık üst kenar, alt kenarda 2–3 px koyu kalınlık (taşın yüksekliği), gölge.
  - *Abanoz* (siyah pul): `#3A3A3A` → `#111` radyal, üstte hafif parlama halkası.
  - *Satranç tahtası:* açık `#EBD9B4` / koyu `#B58863` (klasik), çevresinde koyu ceviz
    çerçeve ve koordinatlar (a–h, 1–8) çerçevenin üstünde açık krem renkte.
- **Vurgular:** seçili / yasal hedef = altın `#F2C14E` (dolu nokta ya da hare); son hamle =
  `#F2C14E` %35 dolgu; tehdit (şah) = kırmızı hare `#E5484D`. Vurgular yumuşak yanıp söner
  (1.2 sn, ease-in-out), sert kenarlı kutu değil.

## 2. Ekran düzeni

```
┌ Üst çubuk: ← Geri · Oyun adı · yer (#kanal / Lobi) · süre ayarı · ⋮ (Kurallar, Ses, Çekil…) ┐
│                                                                │  Panel (≥ 1100 px)   │
│                Rakip(ler)in plakası (üstte / yanlarda)          │  [Sohbet][Hamleler]  │
│                                                                │  [İzleyiciler]       │
│                        T A H T A  /  M A S A                    │                      │
│                                                                │  mesajlar…           │
│                Benim plakam (altta)  · zar / saat / eylem       │  [yaz…]   😀  ➤       │
└ Alt çubuk: hızlı tepkiler (😀👏😂😮😡🤝🔥😢) · hazır sözler ▾ · 🎤 mikrofon · 🔊 ┘
```

- **Telefon (< 700 px):** tahta ekran genişliğinde; plakalar tahtanın üstünde ve altında
  ince şerit; panel alttan açılan sayfa (Sohbet düğmesinde okunmamış rozeti); tepkiler
  tek düğmeden açılan halka.
- **Tablet / dar masaüstü (700–1100 px):** panel sağdan kayan çekmece.
- Tahta her zaman en-boy oranını korur, ortalanır, kenarda en az 16 px boşluk.

## 3. Oyuncu plakası (`PlayerPlate`)

Avatar (48 px; telefonda 36) çevresinde **süre halkası** (kalan süre oranı, 10 sn
altında kırmızı ve nabız), avatarın sağında ad (kalın), altında rütbe rozeti + puan
(`Altın · 1342`), gerekiyorsa taş sayısı / kalan yol / renk göstergesi. Sırası gelen
oyuncunun plakası altın kenarlı ve hafif parlar. Konuşan oyuncunun avatarında yeşil dalga.
Tepki balonu plakanın üstünden çıkar, 2.5 sn kalır, yukarı kayarak kaybolur. Bilgisayar
oyuncusu robot avatarı ve "Bilgisayar" etiketi. Bağlantısı kopan oyuncu soluk + "bağlantı
koptu".

## 4. Hareket

| Olay | Süre / eğri |
|---|---|
| Taş / pul / satranç taşı kayması | 220 ms, `easeOutCubic`; rakibin hamlesi de canlandırılır |
| Zar atma | 650 ms: zarlar yuvarlanır (dönme + sıçrama), son yüzde yerleşir |
| Okey taşı çekme | ortadan elin boş yerine 300 ms yay; atma: ıstakadan sağ köşeye 250 ms |
| Vurulan pul | bara 300 ms kavis |
| Sıra geçişi | plaka parlaması 300 ms |
| Kazanma | sonuç perdesi 400 ms aşağıdan, konfeti 2.5 sn (kazanana), puan değişimi sayarak |

Sürükle-bırak her tahtada: sürüklenen nesne %8 büyür, gölgesi uzar; bırakılamayan yerde
kendi yerine yaylanarak döner. Dokun-dokun da her zaman çalışır (erişilebilirlik).

## 5. Ses

`assets/sounds/game_*.wav` (proje içinde sentezlenir, `tools/oyun_sesleri.py`): pul
koyma (ahşap tık), zar (çalkalama + yuvarlanma), okey taşı (fildişi şıkırtı), satranç
hamle / alma / şah, süre azaldı (tik), sıra sende (yumuşak çan), kazanma (kısa fanfar),
kaybetme (alçak iki nota). Üst çubukta ses aç/kapat; seçim saklanır.

## 6. Bileşenler (`game_kit.dart`)

`GameRoom` (oda arka planı + gölge), `WoodPainter`, `FeltPainter`, `PlayerPlate`,
`ClockBox` (satranç saati: büyük rakam, işleyen tarafta parlak, 10 sn altında kırmızı ve
onda bir saniye), `TurnTimerRing`, `ReactionBubble`, `ReactionBar`, `GameChatPanel`,
`ResultCurtain` (kazanan, puan değişimi, Rövanş / Yeni masa / Çık), `GameSounds`,
`Confetti`, `RankBadge`.

## 7. Metin ve dil

Kısa, sıcak, Türkçe: "Sıra sende", "Rakibin düşünüyor…", "Zar at", "Bitir", "Beraberlik
teklif et". Hata mesajları tahtanın üstünde 2 sn'lik koyu balon, uygulama altı bildirimi
değil. Sayılar tabular rakamla (saat zıplamasın).

## 8. Erişilebilirlik

Her etkileşim dokunarak da yapılır; vurgular yalnız renkle değil şekille de (nokta, halka);
ekran okuyucu etiketleri (Semantics) tahtadaki kareler/haneler için; animasyonları
azaltma ayarı (sistem "reduce motion") süreleri kısaltır.

## 9. Tur 15 iyileştirmeleri (karar 0047)

- **Okey ıstakası telefonda:** dik tutulan telefonda iki katlı ıstaka, kat başına 11 yuva
  (22 yuva, 15 taş; taş genişliği 390 px'te ~31 px, önceki 13 sütunda 26 px idi). Taşlar
  yuvalar ve katlar arasında sürüklenir. Yan çevrilmiş telefonda (masa yüksekliği < 360 px)
  **tek kat**, en az 18 yuva; masanın ortası alçak düzene geçer (küçük başlıklar, okey
  rozeti destenin solunda). Biçim değişince taşlar sıralarını korur (`reflow`). Yan
  çevrilmiş telefonda (yükseklik < 500 px) tüm oyunlarda oyuncu plakaları solda bir sütunda
  durur, tahta tüm yüksekliği alır.
- **Satranç ön hamle:** sıra rakipteyken (ya da hamlem yoldayken) kendi taşım seçilip
  boş tahtada gidebileceği bir kareye (piyonun çaprazları ve rok kareleri dahil) bırakılır.
  Ön hamle iki kare **mavi** (`#3B82C4`) boyanır; seçim de mavidir. Sıra gelince hâlâ
  kurala uygunsa kendiliğinden oynanır (terfi vezir olur), değilse sessizce düşer.
  Başka bir yere tıklamak / dokunmak ya da sağ tık ön hamleyi iptal eder.
- **Ok ve kare işaretleme:** masaüstünde sağ tuşla sürükle (ok) ya da sağ tıkla (kare
  halkası); telefonda uzun bas (450 ms, hafif titreşim) ve sürükle. Renkler: yeşil, Shift
  kırmızı, Alt/Ctrl mavi, ikisi birden sarı. Aynı ok/halka yeniden çizilirse silinir. Sol
  tık / kısa dokunuş hepsini temizler; bir hamle yapılınca da temizlenir. Web'de tahtanın
  üstünde tarayıcının sağ tık menüsü kapanır.
- **Tavla onayı:** sunucu `turn_moves` diyorsa adımlar cihazda (sunucunun kurallarının
  Dart kopyasıyla, `TavlaPos`) oynanır; sol alanın ortasında **Geri al** ve **Onayla**
  çıkar. Onayla, oynanabilen her zar oynanınca altın renkte yanar ve tüm eli tek
  `steps` hamlesiyle gönderir. Sunucu yanıtlamadan önce rakip hiçbir şey görmez.
  Hamle süresi biterse hazırlanan adımlar düşer, bilgisayar oynar. Bir yığının alttaki
  pullarına dokunmak da o haneyi seçer.
- **Tekrar izleme:** hamle listesi kayıt karelerinin farkından çıkarılır: satrançta
  numaralı çiftler ve figürinli cebirsel gösterim, tavlada `Kerem · 24/18, 13/8*` ve zarlar
  (her taraf kendi yönünden sayar; `bar`, `çıkış`), okeyde "attı / yandan aldı / bitirdi",
  XOX'ta kare adı, TKM'de tur sonucu, zarda atışlar, bilgi yarışmasında soru ve cevaplar.
  Geniş ekranda (≥ 1000 px) sağda panel, dar ekranda tahtanın altında kayan şerit. Satıra
  tıklamak o kareye atlar; ← → adım, Home / End baş / son, boşluk oynat / durdur.
- **Çizim simgeler** (`game_icons.dart`): taş (gri, damarlı, ışık alan yüzey), kağıt
  (çizgili, kıvrık köşeli yaprak), makas (çelik ağızlar, kırmızı halkalar, pirinç vida),
  bilgi yarışmasının lambası ve önde olanın tacı. Emoji kullanılmaz.
- **Topluluk oyunları Android'de ve (3.0'dan beri) Linux'ta:** oyunun sayfası uygulamanın
  içinde WebView'de açılır (`webview_all`: Android WebView, Linux'ta WebKitGTK 4.1; karar
  0050 §E); bilet tarayıcıdaki gibi adresin `#ticket=…` kısmında gider, böylece
  `magnup-oyun.js` değişmeden çalışır. Yalnızca sayfanın kendi kökeni görünümde açılır;
  başka bir siteye gitmek isteyen bağlantı açılmaz, sayfanın üstünde "Oyun başka bir siteyi açmak
  istiyor: … · Tarayıcıda aç" çubuğu çıkar ve yalnızca dokununca tarayıcıda açılır (Linux eklentisi
  her çerçeveyi ana çerçeve sayar; kendiliğinden açmak, sürekli yönlendiren bir sayfaya sekme
  açtırırdı). Linux'ta başka siteden gelen iç çerçeveler (iframe) yüklenmez (kurallar `core/game_page.dart`,
  testler `test/game_page_test.dart`). Üst şeritte sayfada geri, yenile, Tarayıcıda aç;
  sayfa açılamazsa "Yeniden dene" ve "Tarayıcıda aç". Web sürümü pencerenin içinde
  (iframe) açmaya devam eder.
  - **Eklenti seçimi (Aralık 2026):** `webview_all` 1.5 (MIT; Android ve wkwebview parçaları
    Flutter'ın BSD-3 kodundan) seçildi: tek paket Android ve Linux'u kapsar, API'si
    `webview_flutter` ile aynı (kod değişmeden geçildi), Linux'ta **WebKitGTK 4.1** ile
    oyun ekranının **içine gömülü** (FlView'in üstünde bir GtkOverlay; ayrı pencere değil),
    bakımı sürüyor. Bakılan diğerleri: `flutter_inappwebview` (kararlı 6.1.5'te Linux yok;
    `flutter_inappwebview_linux` 0.1.0-beta, WPE WebKit ister, Ubuntu'da hazır paket değil),
    `webview_flutter_linux` (0.1.0-dev, WPE + Rust derleme zinciri), `desktop_webview_window`
    (Apache-2.0, WebKitGTK ama ayrı pencere). Bedeli: Linux'ta görünüm Flutter çizimlerinin
    üstünde durur; oyun ekranının üstünde bir pencere ya da menü açılınca görünüm geçici
    gizlenir. `.deb` paketi `libwebkit2gtk-4.1-0`'a bağlıdır (Ubuntu 22.04 ve 24.04'te bu
    adla); derlemek için `libwebkit2gtk-4.1-dev` gerekir (`./build.sh --deps` kurar).

## 10. Sürüm 2.0: 101 okey, dama, turnuvalar, seyirci sohbeti (karar 0048 §E)

- **Dama (Türk daması)** (`game_dama.dart`): tek renkli **akçaağaç** tahta (enine tahta
  levhalar, ince damar, yanık koyu ızgara çizgileri) ceviz çerçevede, koordinatlar
  oyuncunun tarafından okunur (siyah oynayan için tahta döner). Taşlar tornada çekilmiş
  ahşap: fildişi ve abanoz, oyulmuş halka, koyu kenar kalınlığı, gölge. **Dama** iki taş üst
  üste ve küçük altın taç. Etkileşim: kendi taşına dokun ya da sürükle; gidebileceği kareler
  koyu nokta. **Taş almak zorunluyken** yalnız alabilen taşlar seçilir, çevrelerinde altın
  halka ve alt şeritte "Taş almak zorunlu · en çok 2 taş alan yol" yazar. Çok taşlı almada
  iniş kareleri adım adım seçilir (seçilen yol altın çizgi); tek yol kaldıysa hamle bir
  dokunuşta tamamlanır. Son hamle: başlangıç ve bitiş kareleri altın, almalarda yol çizgisi
  ve alınan karelerde soluk kırmızı çarpı. Taş kayar (yol uzunluğu kadar uzun), sesi
  satrançla ortak (`move`, `capture`). Beraberlik teklifi menüden; gelen teklif tahtanın
  ortasında kart (Kabul et / Reddet). Yan panelde "Hamleler": numaralı çiftler, `d4×d6×d8 ♛`.
- **101 okey** (`game_okey101.dart`): okeyin malzemeleri (çuha, ceviz, fildişi taş, iki katlı
  ıstaka). Masanın üst şeridinde soldan alınacak taş (altın parıltıyla alınabilir), deste,
  gösterge, okey ve el (`El 2/3`), **Puan tablosu**, kendi attığın taşlar (bırakma yeri).
  Ortada **açılan perler**: oyuncu oyuncu gruplanmış ("Ece · seriden açtı"), küçük taşlarla.
  **Gruplar ıstakadan okunur:** yan yana duran taşlar bir gruptur, boşluk grubu bitirir
  (gerçek ıstakadaki gibi); her geçerli grubun altında küçük altın etiket "Seri 33" /
  "Grup 24" / "Çift". Etikete dokunmak o grubu "Aç / Diz"in dışında bırakır (üstü çizili).
  Alt çubukta "Perlerin 87 / 101" (101'e varınca altın), **Aç · 115** / **Çiftten aç** /
  **Diz** ve **At**. **İşlemek:** bir taşı seç (ya da sürükle) → masada uyduğu perler altın
  çerçeveyle parlar → pere dokun / bırak. Soldan alınan taş ıstakada parlar ("bu elde kullan").
  Ceza yazılacak bir atışta (okey, işlenebilen taş, kullanılmamış yan taş) onay sorulur.
  El sonu: masanın ortasında kart (her oyuncunun elinde kalan taşlar, elin puanı, toplam,
  "Yeni el 9 sn sonra"). Oyuncu plakasında "21 taş · seriden açtı · 120 puan".
- **Turnuvalar** (`games_tourney.dart`): lobide **Salon / Turnuvalar** sekmeleri. Turnuvalar:
  lacivert çuha üstünde küçük eşleşme ağacı çizimli başlık, "Sürenler", "Kayıtlar açık",
  "Bitenler" kartları (oyunun resmi, durum rozeti, biçim, oyuncu sayısı, saat, ödül rolü,
  "Kaydoldun"). Turnuva sayfası: bilgiler, düğmeler (**Masana git** altın, Katıl, Kaydımı sil,
  Çekil, Şimdi başlat, İptal et), **Eşleşme ağacı** (eleme: her tura bir sütun, maç kutuları
  eşit yükseklikte, çizgilerle bağlı; benim maçım vurgulu; canlı masada "Oynanıyor · izle")
  ya da **Turlar** (lig, İsviçre) ve **Puan durumu** (puan ½'li, O G B M, Buchholz, SB;
  bitince ilk üçe kupa). Turnuva masası açılınca bekleme odası yerine "Hazırım" kartı:
  iki oyuncu, hazır işaretleri, gelmeyenin hükmen kaybetmesine kalan süre.
- **Oyuna çağır:** profil kartında ve kişi menüsünde. Oyun seçme penceresi (oyunların
  resimleriyle); seçince özel masa hemen açılır, davet gider. "Ayarlarla aç…" tam pencereyi açar.
- **Seyirci sohbeti:** sohbet panelinde **Masa** (oyuncular yazar, herkes okur) ve
  **İzleyiciler** (izleyiciler yazar). Oyuncu için İzleyiciler varsayılan **gizli**; "İzleyici
  sohbetini göster" ile açar, "Gizle" ile kapatır (sunucu, açmayan oyuncuya izleyici
  satırlarını hiç göndermez: kimse hamle fısıldayamaz).
- **Masada ses:** alt çubukta sesteki kişilerin küçük avatarları; konuşanın çevresinde
  yeşil halka ve parıltı, sessizdekinde kırmızı mikrofon işareti; üzerine gelince adlar.
  Düğmeler geniş ekranda yazılı: "Mikrofon açık / kapalı", "Ses açık / kapalı" (masanın
  sesini kapatır, kimseyi duymazsın), bas-konuş kipinde basılı tutulan "Bas konuş" düğmesi,
  ayrıl. İzleyici yalnız dinler ("Sesi dinle"); katılmadan önce "Sese katıl (2)".

## 11. Kâğıt oyunları: pişti, batak, King (Tur 16, karar 0048)

Kurallar sunucuda (`crates/magnupd/src/games/pisti.rs`, `batak.rs`, `king.rs`; ortak parça
`cards.rs`), tek masa ekranı uygulamada (`app/lib/ui/game_card_table.dart`), kartların
çizimi `game_cards.dart`'ta.

### 11.1 Kartlar

- **Tamamen çizim:** her kart vektör yollarla çizilir (telif yok, her boyutta keskin).
  Fildişi kâğıt (`#FFFDF7` → `#F4EEE1`), ince basılı kenar, köşelerde Türkiye'de satılan
  destelerdeki gibi **A K Q J** ve altında renk simgesi; sağ altta aynısı ters. 2–10 klasik
  pip dizilimi (alt yarıdakiler ters), aslarda büyük simge (maça ası halkalı).
- **Resimli kartlar** iki başlı figür: papaz taçlı ve sakallı, kız taç bantlı, vale tüylü
  şapkalı; her rengin cübbesi ayrı (maça lacivert, kupa kırmızı, karo yeşil, sinek mor),
  altın şeritler, cübbede küçük renk simgeleri, ellerinde asa / çiçek / mızrak.
- **Arka yüz:** koyu kırmızı, altın **sekiz köşeli yıldız** örgüsü, ortada madalyon.
- Renkler: kırmızı `#C4202F`, siyah `#1B1B1F`. Ekran okuyucu her kartı Türkçe adıyla okur
  ("Maça papazı", "Karo onlusu"); kapalı kart "Kapalı kart".
- Sesler (`tools/oyun_sesleri.py`): `game_card` (kart çuhaya), `game_deal` (dağıtma),
  `game_sweep` (el toplanır).

### 11.2 Masa

- Ceviz kenarlı yeşil çuha. **Ben altta**, elim yelpaze gibi açık (13 kartta hafif yay ve
  eğim); diğerleri sağda, karşıda, solda kapalı kartlarıyla (sayısı yanında). Sıra sağa
  döner (koltuk + 1), okeydeki gibi.
- Ortada el (batak, King: her oyuncunun kartı kendi tarafına yakın, çapraz) ya da pişti
  yığını (hafif dağınık, kapalı üç kart altta) ve solunda deste (kalan kart sayısıyla).
  Piştide alınan kartlar: benim tarafım sol altta, karşı taraf sağ üstte, sayı ve pişti
  rozetiyle.
- Sol üstte bilgi çipleri (el, ihale, koz rozeti, King'de oyun ve seçen), sağ üstte
  **Son el**, **Puan tablosu** ve **Sırala** (renge göre: renkler sırayla, kozlu oyunda koz
  başta / sayıya göre; piştide varsayılan sayıya göre).
- Oynayabileceğim kartlar sıra bende iken hafifçe kalkar, oynayamadıklarım kararır.
  **Fareyle** tek tık oynar; **dokunmatikte** ilk dokunuş seçer (altın hare, "yeniden dokun
  ya da yukarı kaydır"), ikinci dokunuş ya da yukarı kaydırma oynar. Kurala aykırı bir
  kart denenirse sunucunun gerekçesi tahtanın üstünde yazar ("Yerdeki renge uymalısın
  (kupa)", "Koz henüz kırılmadı…").
- Oyuncu plakalarında: piştide alınan kart ve pişti sayısı; batakta el, ihale / söz, puan;
  King'de el, bu elin puanı, toplam.

### 11.3 Hareket

Sunucu her görünümde herkese açık bir **olay günlüğü** (`log`, numaralı) gönderir; masa
görmediği kayıtları sırayla oynatır, böylece bilgisayarın hızlı hamleleri insan hızında
görünür:

| Olay | Canlandırma |
|---|---|
| Dağıtma | kartlar ortadan (piştide desteden) koltuklara 260 ms, kart başına 22–45 ms arayla; benimkiler eline yerleşip sıralanır |
| Kart atma | koltuğundan ortaya 280 ms yay; sonraki için 420–520 ms (bilgisayar biraz daha yavaş) |
| El toplama | dört kart 700 ms görünür (alanın kartı altın hareli), sonra kazanana kayar |
| Pişti / alma | yığın 620 ms sonra alan tarafa süpürülür, kapalı kartlar açılarak; pişti için altın şerit "Pişti! +10" / "Vale pişti! +20" |
| İhale, pas, söz, koz, King oyunu | koltuğun yanında fildişi balon (1.9–2.4 sn) |

Çok geride kalınırsa (40 kayıttan fazla ya da günlükte boşluk) masa doğrudan son duruma
geçer. Kendi kartım tıklanınca hemen uçar; sunucu reddederse eline döner. Sistem
"azaltılmış hareket" isterse bekleme yok.

### 11.4 Paneller

Çuhanın ortasında koyu cam panel, yalnızca canlandırma bitince:

- **Batak ihalesi:** "İhaleyi aç / İhale: Deniz 6", yasal sayılar ve **Pas**. Koz batakta
  "Kaç el alacaksın?" 1–13 ve puan kuralı.
- **Koz seçimi:** dört renk düğmesi, her birinde elimdeki kart sayısı.
- **King oyun seçimi:** altı ceza kutusu (ad, ceza, "1 kez kaldı" / "Oynandı"; hakkım yoksa
  sönük) ve "Koz oyunu seç (2 hakkın var)" → dört renk. Üstte kalan haklarım.
- **El sonu:** başlık ("Deniz ihaleyi yaptı (6)", "3. el bitti · Kız almaz"), tablo (piştide
  kart / as / vale / sinek ikilisi / karo onlusu / çok kart / pişti; batakta el, bu el,
  toplam; King'de bu el ve toplam), 8 saniyelik altın çubuk ve **Devam**. Herkes "Devam"
  derse yeni el hemen gelir; demezse süre dolunca gelir. Bu bekleme hamle süresine sayılmaz.
- Sıra başkasındayken: "Deniz ihaleyi düşünüyor…", "Kerem oyunu seçiyor…".
- **Puan tablosu** penceresi el el (King'de seçen ve oyun, kalan ceza oyunları), **Son el**
  penceresi son elin dört kartı ve alanı.

### 11.5 Ekranlar

- Masaüstü (≥ 1100 px): kart genişliği ~ ekranın 1/10'u (54–100 px), plakalar masanın
  çevresinde, sağda sohbet paneli.
- Dik telefon (390 × 844): kart 44–66 px, 13 kart üst üste binerek sığar (görünen pay
  ~26 px; köşe indisi okunur), plakalar üstte üç, altta ben.
- Yan telefon (844 × 390): plakalar solda sütunda, masa tüm yüksekliği alır, kart yüksekliğin
  ~1/5'i; paneller üstten açılır.

### 11.6 Bilgisayar oyuncular

- **Pişti:** önce pişti, sonra değerli yığını eşiyle alır; valeyi değerli ya da büyük yığına
  (ya da son elde) saklar; atarken görülen kartları sayar, rakibin alma ihtimali düşük ve
  sayı değeri az kartı atar (boş yere atarken daha temkinli).
- **Batak:** eli koza göre sayar (onurlar, uzunluk, kısa renkte koz kesme); ihaleyi elinin
  değerine kadar birer birer artırır, eşliyken ortağının ihalesinin üstüne çıkmaz; kozu en
  güçlü renkten seçer. Oyunda kazanan kartı ucuz yoldan atar, ortağı eli tutuyorsa küçük
  atar; en büyük kalan kartları (sayarak) önce oynar.
- **King:** koz hakkı varken eli güçlüyse (≥ 5 el) koz, değilse elinin en az zarar
  göreceği cezayı seçer (ör. kupa papazı kısa kupayla eldeyse rıfkı seçmez). Cezada eli
  almayacak en büyük kartı atar, yer yoksa cezalı kartları ve büyükleri atar; son ikide
  ilk ellerde büyükleri harcar.

## 12. Sürüm 3.0: dörtlü turnuvalar, dama saati ve ön hamle, 101 masa kuralları (karar 0050 §B–D)

### 12.1 Dama saati ve ön hamle

- **Saat:** satrançtaki seçeneklerin aynısı (1+0, 3+2, 5+0, **5+3**, 10+0, 15+10, 30+0,
  süresiz); varsayılan **5+3** (panel: Ayarlar → Dama → Varsayılan saat). Plakalarda satranç
  saati, son 10 saniyede tik sesi. **Süresi biten kaybeder** (karşı tarafın kazanacak taşı
  olup olmadığına bakılmaz: damada "yetersiz taş" diye bir beraberlik yok, kural basit
  tutuldu). Bilgisayara karşı oynarken bilgisayar hemen cevap verir; oyuncunun artı süresi
  yine eklenir.
- **Ön hamle:** sıra rakipteyken kendi taşına dokun (ya da sürükle), sonra gideceği kareye:
  iki kare mavi olur, alt şeritte mavi **Ön hamle** rozeti. Seçilebilen kareler sade: taş bir
  ya da iki kare ileri/yana (iki kare: bir alma), dama düz çizgide her yere. Sıra gelince bu
  iki kare arasında **kurallara uyan bir hamle** varsa oynanır (birden çok yol varsa ilki;
  hepsi en çok alan yollardır); yoksa sessizce düşer — ör. rakibin hamlesiyle taş almak
  zorunlu olduysa sıradan bir ön hamle düşer. Tahtaya bir dokunuş ön hamleyi iptal eder.
  Bir kerede tek ön hamle.

### 12.2 101 okey masa kuralları

Masa açılırken seçilir, hepsi varsayılan kapalı (kapalıyken pagat.com kuralları). Seçilenler
masanın üst şeridinde "El 1/3" altında altın yazıyla ("Eşli · Katlamalı · Okey değiştirme ·
Gösterge") ve lobide masa kartında görünür.

| Kural | Seçilen kural | Neden |
|---|---|---|
| **Okeyi gerçek taşla değiştirme** | Açmış oyuncu, açtığı elden sonraki ellerde, kendi sırasında masadaki bir seri ya da gruptaki okeyin yerini tuttuğu **gerçek taşı** koyup okeyi alır (gruptaki okey için o sayının eksik renklerinden biri). Elde bir kez. Alınan okey **aynı elde** bir pere işlenmeli ya da dizilmeli: atılamaz, elde tutulursa atışta 101 ceza. Çiftlerdeki okey alınmaz. | Kahvehanelerde yaygın "okey alma"; aynı elde kullanma şartı okeyin ele saklanmasını önler. |
| **Katlamalı açma** | Sonra açan, o eldeki **en yüksek seri açılışını geçmeli** (ör. biri 120 ile açtıysa en az 121; her zaman en az 101). Çiftle açanlar kendi aralarında: en çok kaç çiftle açıldıysa **bir fazlası** (5 → 6 → 7). Alt çubuk "Perlerin 87 / 121", "5 / 6 çift" gösterir. | Yöresel adıyla "katlama": açış barajı her açılışla yükselir. |
| **Eşli 101** | Karşılıklı oturanlar eş (koltuk 1-3 ve 2-4). Biri bitirince **eşi o el hiçbir şey yazmaz** (cezaları yine sayılır). Açamayan, eşi açmış olsa da 202 yazar. Oyun sonunda takım toplamı küçük olan takım kazanır, iki eş birlikte. Plakada "eşin", perlerin başında "Eşin Ece · seriden açtı", puan tablosunda "Takım" satırı, el sonu kartında takım toplamları. Yalnız dört kişilik masada; turnuvada yok. | okey.gg ve salonlardaki eşli kural. |
| **Göstergeyi gösterme** | Elinde **göstergenin eşi** olan oyuncu kendi **ilk turunda** (ilk taşını atana kadar, çekmeden önce de) gösterirse o el **−101** yazar; iki eşi de varsa iki kez. Gösterge taşının altında altın **Göster −101** düğmesi çıkar. | En yaygın salon kuralı: gösteren kendine eksi yazar. |

- **Okeyi almak (arayüz):** ıstakadan gerçek taşı seç; okeyini alabileceğin per **mavi**
  parlar (işlenebileceği perler altın). Mavi pere dokunmak okeyi alır, taş da uyuyorsa
  "İşle / Okeyi al" diye sorulur. Okey alınınca üstte "Yerden aldığın okeyi bu elde bir pere
  işle" yazar; başka bir taşı atarken 101 ceza uyarısı çıkar.
- **Bilgisayar oyuncular:** göstergeyi her zaman gösterir, açarken katlamalı barajına bakar,
  açtıktan sonra uyan bir okeyi alıp hemen işler, eşli oyunu normal oynar.

### 12.3 Okeyde birkaç el

Masa açılırken **El sayısı** (1, 2, 4, 6, 8; varsayılan 1 = klasik tek el). Birden fazla elde
dağıtan her el bir sağa geçer; eli bitiren puanını yazar (1; çifte ya da okey atarak 2; ikisi
birden 4), en yüksek toplam kazanır. El arasında masanın ortasında kart: elin sonucu, el
puanları ve toplam, "yeni el birazdan dağıtılıyor"; plakada "14 taş · 3 puan".

### 12.4 Dörtlü turnuvalar

Kurallar: [TURNUVA.md](TURNUVA.md) §2.1. Arayüz (`games_tourney.dart`):

- **Turnuva aç:** okey ya da 101 okey seçilince biçimler "Masa elemesi · Her masadan ilk iki",
  "Puan ligi · Masalar her tur karışır", "İsviçre usulü masalar · Puanı yakınlar bir masada";
  **El sayısı (her masada)**, 101 için üç masa kuralı (eşli yok, nedeni yazılı), lig ve
  İsviçre'de **Tur sayısı** (2–6). "Gelmeyenin yerine bilgisayar oynar (son sıraya yazılır)".
- **Masa elemesi görünümü:** her tura bir sütun (telefonda alt alta), her masa bir kart: "Masa
  2", dört satır (sıra, ad, kazandığı puan, üst tura çıkanlarda yeşil ok), bilgisayar
  koltukları soluk "Bilgisayar"; canlı masada alt şerit "Oynanıyor · izle" / "Masa açıldı ·
  masana git". Bay "Bay · masasız geçer" kartı. Sütunlar arasında ok.
- **Lig / İsviçre:** turlar alt alta, masa kartları ızgarada (telefonda tek sütun).
- **Puan durumu:** #, oyuncu, Puan (masa elemesinde "Vardığı tur": … / Final masası /
  Şampiyon), Masa, 1. (masa birinciliği), İsviçre'de Buchholz, Oyun puanı; altında sıralama
  kuralı tek satır.
