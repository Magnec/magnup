# Turnuvalar

Karar: [0048 §E](kararlar/0048-surum-2-0-kapsami.md). Sürüm 2.0. Bu belge önce kullananlar
için (oyuncu, yönetici), sonra teknik ayrıntı için yazıldı. Protokol: [PROTOCOL.md §28](../protokol/PROTOCOL.md),
panel: [PANEL.md](PANEL.md) → Oyunlar → Turnuvalar.

## 1. Oyuncu için

- **Nerede:** uygulamada **Oyunlar → Turnuvalar**. Üstte sürenler, sonra kayıtları açık
  olanlar, en altta son bitenler. Bir kartın üstünde oyun, biçim, süre, oyuncu sayısı,
  başlangıç (ya da sürüyorsa tur, bittiyse kazanan) ve varsa ödül rolü yazar.
- **Katılmak:** turnuvanın sayfasında **Katıl**. Başlangıca kadar **Kaydımı sil** ile
  çıkabilirsin. Kayıt, başlangıç saatinde (ya da açan kişi "Şimdi başlat" deyince) kapanır.
- **Sıralama (seed):** başlangıçta oyuncular, o oyundaki puanlarına (Elo) göre sıralanır;
  eşitse önce kaydolan önde. Elemede üst sıradakiler birbirine en geç rastlar.
- **Maç:** turun eşleşmeleri belli olunca sunucu her maç için bir masa açar ve iki oyuncuyu
  oturtur. Uyarı gelir ("Turnuva masan hazır"); turnuva sayfasında **Masana git** çıkar.
  Masaya gidince "hazır" sayılırsın (masada **Hazırım** düğmesi de var). İkiniz de hazır
  olunca oyun başlar. Masada geri sayım görünür: **gelmeyen, süre dolunca hükmen kaybeder**
  (turnuvayı açan 2, 5, 10 ya da 20 dakika seçer; varsayılan 5). İkiniz de gelmezseniz lig
  ve İsviçre usulünde maç ikinize de yenilgi yazılır; elemede üst sıradaki geçer.
- **Puan:** turnuva maçları normal oyundur; puanını (Elo) ve rütbeni etkiler, geçmişe ve
  tekrar izlemeye girer. Hükmen kazanılan maç puanı değiştirmez (oynanmadı).
- **Çekilmek:** turnuva sürerken **Çekil**: kalan maçların hükmen kaybedilir; oynadığın
  maç sürüyorsa çekilmiş sayılırsın.
- **İzlemek:** turnuva masaları lobidedir; eşleşme ağacında / turlarda "Oynanıyor · izle"
  ile girilir. İzleyiciler kendi sohbetlerinde konuşur (§ seyirci sohbeti,
  [OYUN-TASARIM.md §10](OYUN-TASARIM.md)).
- **Bitince:** kazanan duyurulur, ödül rolü varsa kazanana kendiliğinden verilir.

## 2. Biçimler

| Biçim | Nasıl | Beraberlik | Eşitlik bozma |
|---|---|---|---|
| **Eleme** (tek eleme) | Kaybeden elenir. Oyuncu sayısı 2'nin kuvveti değilse üst sıradakiler ilk turda **bay** geçer (ör. 5 kişide 1., 2., 3. sıra bay; 4. ile 5. oynar). Turlar: … Çeyrek final, Yarı final, Final. | Masa yeniden açılır, renkler değişir. Üst üste 3 beraberlikte üst sıradaki geçer. | Sıralama: varılan tur, sonra galibiyet, sonra seed. |
| **Lig** (herkes herkesle) | Daire yöntemiyle (Berger) her tur herkes bir maç yapar; tek sayıda oyuncuda her tur biri dinlenir. **Çift devre** seçilirse ikinci devrede renkler değişir. En çok 16 oyuncu. | ½ puan | Puan, Sonneborn-Berger (yendiklerinin puanı + berabere kaldıklarının puanının yarısı), galibiyet, seed. |
| **İsviçre usulü** | Tur sayısı seçilir (varsayılan: oyuncu sayısını ikiye bölerek bir kişi kalana kadar, ör. 8 kişide 3, 16 kişide 4). Her tur aynı puandakiler eşleşir: puan grubunun üst yarısı alt yarısıyla (Hollanda usulü). Kimse aynı rakiple iki kez oynamaz (başka yol yoksa oynar). Tek sayıda oyuncuda en alttaki ve daha önce bay geçmemiş olan **bay** alır (1 puan). Renk: daha az beyaz oynamış olan beyaz. | ½ puan | Puan, Buchholz (rakiplerin puanları toplamı), Sonneborn-Berger, galibiyet, seed. |

Puanlar: galibiyet 1, beraberlik ½, yenilgi 0 (sunucuda yarım puan birimiyle tutulur).

**Hangi oyunlar?** İki kişilik yerleşik oyunlar: satranç, tavla, dama, XOX, taş kağıt
makas; 3.0'dan beri **okey ve 101 okey dörtlü masalarla** (§2.1). Sunucuda kapalı oyunla
turnuva açılmaz.

### 2.1 Dört kişilik turnuvalar: okey ve 101 okey (sürüm 3.0, karar 0050 §B)

Maç burada bir **masadır**: dört koltuk, boş kalanlara bilgisayar oturur. Masada oyunun
kendi sıralaması geçerlidir: okeyde ellerden toplanan puan (yüksek iyi), 101 okeyde ceza
puanı (düşük iyi). Eşit puandakiler aynı sırayı paylaşır.

| Biçim | Nasıl |
|---|---|
| **Masa elemesi** | Oyuncular sıralamaya göre masalara yılan gibi dağıtılır (1→A, 2→B, 3→B, 4→A, …), her masa aşağı yukarı aynı güçte. Her masanın **ilk iki kişisi** üst tura çıkar (eşitlikte üst sıradaki). Dört ya da daha az kişi kalınca **final masası** oynanır, birincisi kazanır. Masalar üç ya da dört kişiliktir; yalnız beş kişide bu olmaz, o zaman birinci sıradaki bay geçer (dört kişi oynar, iki kişi ve bay final masasına). Ör. 16 kişi → 4 masa → 8 kişi → 2 masa → final. |
| **Puan ligi** | Tur sayısı seçilir (1–10, varsayılan 3). Her tur masalar yeniden kurulur: aynı kişilerle olabildiğince az oturulur (16 kişide üç tur hiç tekrar olmadan; 8 ya da 12 kişide ikinci turda her masada bir tekrar kaçınılmazdır). |
| **İsviçre usulü masalar** | Tur sayısı seçilir (varsayılan 3). İlk tur sıralamaya göre (ilk dört bir masada), sonra her tur puanı yakın olanlar aynı masada oturur; daha önce aynı masada oturmuş olanlar ancak başka yol yoksa yine bir araya gelir. |

- **Masa boyu:** olabildiğince az masa, boyları olabildiğince eşit (5 → 3 + 2, 6 → 3 + 3,
  9 → 3 + 3 + 3, 13 → 4 + 3 + 3 + 3). Eksik koltuklara bilgisayar oturur.
- **Sıralama puanı** (lig ve İsviçre): 1. **3**, 2. **2**, 3. **1**, 4. **0**. Aynı sırayı
  paylaşanlar o sıraların puanını bölüşür (ör. iki kişi ikinci: 2 ve 1'in ortalaması 1½).
  Bilgisayar da sıraya girer (onu geçmek de sayılır), puanı tutulmaz.
- **Eşitlik bozma:** lig: puan, masa birinciliği sayısı, oyun puanı, sıralama; İsviçre: puan,
  Buchholz (masa arkadaşlarının puanları toplamı), oyun puanı, sıralama; masa elemesi:
  vardığı tur, o turdaki masa sırası, oyun puanı, sıralama. **Oyun puanı** masalardaki
  puanların toplamıdır (101 okeyde ceza puanı ters çevrilir: az ceza, yüksek oyun puanı).
- **Gelmeyen:** süre dolunca en az iki kişi hazırsa oyun başlar, gelmeyenin yerine bilgisayar
  oynar, gelmeyen **son sıraya** yazılır. Masada birden az kişi kalmışsa oyun olmaz: gelen
  birinci, gelmeyenler son.
- **Çekilen:** turnuvadan çekilen ya da hamle süresini üst üste kaçıran kişinin yerine o
  oyunun sonuna kadar bilgisayar oynar; o kişi masada son sıraya yazılır, sonraki masalarda
  da son.
- **El sayısı:** okey masaları birkaç el oynar (2, 4, 6 ya da 8; varsayılan 4: herkes bir kez
  dağıtır), her eli bitiren puanını yazar. 101 okey masaları 1, 3 ya da 5 el (varsayılan 1;
  tek el bile dört kişiyi de sıralar). 101'de okeyi değiştirme, katlamalı açma ve göstergeyi
  gösterme seçilebilir; **eşli 101 turnuvada yoktur** (sıralama kişi başınadır).
- **Puan (Elo):** dört kişi de insan olan masa normal oyun gibi puanlanır; bilgisayarlı masa
  puanlanmaz.

## 3. Yönetici için

- **Kim açar:** sunucu sahibi, `ADMIN` ya da `MANAGE_GAMES` (Moderatör) izni olanlar.
  Panel → Oyunlar → Ayarlar → **Üyeler turnuva açabilir** açıksa `GAMES` izni olan herkes.
  Açan kişi kendi turnuvasını başlatır ve iptal eder; yöneticiler hepsini.
- **Ayarlar:** ad, oyun, süre (satrançta saat, diğerlerinde hamle süresi; turnuva açılırken
  sabitlenir), biçim, en çok oyuncu (2–64; ligde 16), İsviçre'de tur sayısı, ligde çift devre,
  başlangıç zamanı (en erken 1 dakika, en geç 30 gün sonra; kayıtlar o ana kadar açık),
  gelmeyen için süre, **ödül rolü** (kazanana verilir; `@herkes`, yönetici rolleri ve
  kendi rolünden yüksek roller seçilemez), **duyuru kanalı**, açıklama.
- **Duyurular** (seçilen kanalda, sunucunun kendi hesabından): turnuva açıldı, başladı
  (ya da yeterli katılımcı olmadığı için başlayamadı), her yeni tur ("Final başlıyor"),
  bitti (kazanan ve ilk üç), iptal edildi.
- **Panelde:** Oyunlar → **Turnuvalar**: liste, "Turnuva aç", "Başlat" (kayıt aşamasında
  en az iki oyuncuyla), "İptal", "Ayrıntı" (puan durumu, turlar, maçlar). Bir maç takılırsa
  ayrıntıda **Sonucu gir** (a kazandı / b kazandı / ligde ve İsviçre'de berabere): masa
  kapanır, turnuva devam eder. Her işlem denetim kaydına yazılır (`tourney.create`,
  `tourney.cancel`, `tourney.result`, `tourney.prize`).
- Başlangıçta en az iki oyuncu yoksa turnuva kendiliğinden iptal olur.

## 4. Teknik

### 4.1 Veri (şema 25, 29)

- `tournaments`: ad, oyun (`kind`), biçim (`elim|league|swiss`), `options` (`time`,
  `move_time`, `double`), açıklama, açan, `starts`, `max_players`, `prize_role`, `channel`,
  `forfeit_s`, `rounds` (başlayınca kesinleşir), `round` (şu anki), `status`
  (`open|running|done|cancelled`), `winner`, `ended`.
- `tournament_players`: kayıt anı, o anki puan (`rating`), `seed` (başlangıçta), `withdrawn`.
- `tournament_matches`: tur, sıra (`slot`), `a`, `b` (NULL: bay), `table_id` (canlı masa),
  `result` (`a|b|draw|bye|none`), `reason`, oynanan oyun sayısı (`games`, eleme
  tekrarları), `game_id` (son oyunun `game_results` kaydı; tekrar izleme), `started`, `ended`.
  Şema 29 (dörtlü masalar): `seats` (masadaki kişiler, koltuk sırasıyla, JSON), `places`
  (her birinin masadaki sırası), `scores` (oyun puanı, yüksek iyi); `result` `done|bye`.

### 4.2 Akış

- Kurallar saf işlevlerle `crates/magnupd/src/games/tourney.rs`'de: `seed_order`,
  `elim_first_round`, `round_robin`, `swiss_pair` (geri izlemeli, rövanşsız; olmazsa
  rövanşa izin verir), `standings` (Buchholz, SB, varılan tur). Dörtlü masalar için:
  `table_sizes`, `group_elim_round` (bay ve yılan dağıtımı), `group_tables` (lig ve
  İsviçre: tekrar eden masa arkadaşı çok pahalı, puan farkı ucuz bir maliyetle takas
  araması; yerel çukurdan çıkmak için belirli bir tohumla sarsıp yeniden arar, iş bütçesi
  sınırlı: 64 kişide bile tick'i bekletmez), `places_from`, `place_points`, `group_standings`,
  `elim_through`. Birim testleri orada.
- Kayıt, masa ve akış `api_tourney.rs`'de. Oyun saati her saniye `games_api::tick` çalışır;
  sonunda `tourney_api::tick` çağrılır (kilitler bırakılmış olarak):
  1. Biten turnuva masalarının sonuçları maçlara yazılır.
  2. Başlangıç saati gelenler başlar (seed, ilk tur; ligde bütün fikstür).
  3. Sürenlerde şu anki turun masası olmayan maçlarına masa açılır (sunucu yeniden
     başladıysa da: masalar bellektedir, maç veritabanında).
  4. Tur bittiyse sonraki tur (eleme: kazananlar sırayla eşleşir; İsviçre: yeniden eşleme)
     ya da bitiş (sıralama, kazanan, ödül rolü, duyuru).
- Dörtlü masa (`api_tourney.rs` `open_group_table`): kişiler koltuk sırasıyla, kalan
  koltuklar bilgisayar; `TourneyLink.users` koltuğun kime verildiğini, `absent` gelmeyen ya
  da çekilenleri tutar. `Table::tourney_tick` süre dolunca en az iki hazır kişiyle oyunu
  bilgisayarlarla başlatır; `Table::bot_takes_over` çekilen / süreyi kaçıranın koltuğuna
  bilgisayar oturtur. Sonuç `take_group_result` ile `places`/`scores`'a yazılır,
  `advance_group` sonraki turu kurar.
- Turnuva masası (`Table.tourney`): iki oyuncu oturtulmuş açılır; `game.join` "hazırım"dır;
  ikisi hazır olunca oyun başlar. Beklerken `deadline` geçerse `Table::tourney_tick` hükmen
  sonuç yazar (`forfeit`: puan değişmez, kayıt yapılmaz). Turnuva masasında rövanş yok;
  masayı yalnızca `MANAGE_GAMES` kapatır (sonuçsuz kapanan masa yeniden açılır; yönetici
  sonucu panelden girer). Masa adı "Turnuva · Yarı final", yeri lobi (herkes izleyebilir).
- Uyarılar: masa açılınca iki oyuncuya `game.alert {kind: "tourney"}`; bağlı olmayana
  sunucu hesabından özel mesaj ("… masan hazır. 5 dakika içinde gelmezsen hükmen
  kaybedersin."). Her değişiklikte bağlı herkese `tourney.updated {tournament: özet}`;
  uygulama sayfayı açıksa ayrıntıyı yeniden ister.
- Puan: masalar normal masa gibi `record()`'dan geçer; iki kişi oynadığı için puanlıdır.

### 4.3 Testler

- Birim: `games::tourney::tests` (bay dağıtımı, Berger fikstürü 2–9 kişi, İsviçre eşlemesi
  ve bay, Buchholz/SB, eleme sıralaması), `games::table_tests::tournament_tables_wait_for_both_and_forfeit`.
- Birim (3.0): `table_sizes_and_elimination_tables`, `league_tables_avoid_repeat_table_mates`,
  `swiss_tables_seat_similar_scores_without_repeats`, `places_points_and_group_standings`,
  `games::table_tests::four_player_tournament_tables_start_with_computers_for_the_absent`.
- Uçtan uca (3.0): `four_player_tournaments_elimination_and_league_with_computers` — altı
  kişilik 101 okey masa elemesi (iki masa, biri gelmeyince bilgisayarla başlar, final masası,
  ödül rolü, duyuru) ve beş kişilik okey puan ligi (elle girilen masa sonucu, oyun sırasında
  çekilen kişinin yerine bilgisayar).
- Uçtan uca (`tests/server.rs`): `tournaments_elimination_with_bye_replay_prize_and_swiss_forfeit`
  — 3 kişilik eleme (bay, yarı final, berabere biten finalin renk değişip yeniden
  oynanması, ödül rolü, kanal duyuruları, puanlar), üyelerin açabildiği İsviçre turnuvası
  ve hükmen galibiyet, panelden liste / açma / iptal.
