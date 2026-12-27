# Çok dil tasarımı (4.0)

Karar: [0053](kararlar/0053-surum-4-0-kapsami.md) §A. Bu belge kod yazılmadan önce kuruldu;
uygulama buna göre yapılır.

## 1. Bugünkü durum

- Uygulamada ~2.000, sunucuda ~1.400 Türkçe metin kodun içinde yazılı; panel (~3.900 satır)
  tamamen Türkçe. Yalnız site iki dilli (`site/`, `/en/`).
- Sunucu hataları `{code, msg}`: `code` zaten makine dili (≈390 yerde `ApiError::new`), `msg`
  Türkçe metin.
- Kanal sistem satırları (`post_system_channel`, toplu silme, turnuva…) Türkçe metin olarak
  veritabanına yazılıyor.
- Komutlar: sunucuda 23 yerleşik komut, uygulamada 9 istemci komutu; adlar ve seçenek adları
  Türkçe (`/zar`, `/yasakla kişi süre gerekçe`, `/katıl`).
- Uygulamada `flutter_localizations` var ama yalnız `Locale('tr')`.

## 2. İlkeler

1. **Makine dili İngilizce, insan dili çeviri dosyasında.** Komut adları, seçenek adları,
   hata kodları, olay adları, ayar anahtarları İngilizce ve değişmez. Kullanıcının gördüğü her
   cümle bir **anahtar** ile çeviri dosyasından gelir.
2. **Sunucu cümle değil anahtar gönderir;** cümleyi okuyanın cihazı kendi dilinde kurar.
   Böylece aynı kanalda herkes kendi dilini görür ve yeni dil eklemek sunucuya dokunmayı
   gerektirmez.
3. **Yedek zinciri:** istenen dil → İngilizce → Türkçe → anahtarın kendisi. Eksik çeviri asla
   boş ekran ya da çökme yapmaz.
4. **ICU MessageFormat:** çoğul (`{count, plural, one{…} other{…}}`; Rusça/Ukraynaca/Arapça
   için few/many/zero), cinsiyetsiz yazım, yer tutucular adla (`{user}`), sıralama dile göre.
5. **Sağdan sola (RTL)** baştan desteklenir: Flutter `Directionality`; düzenlerde
   `EdgeInsetsDirectional`, `start/end`; simgeler gerekiyorsa yansıtılır. Panelde `dir="rtl"`.
6. **Türkçe özel durumlar** (ek uyumu: #genel'de / #oyun'da) yalnız Türkçe biçimlendiricide
   kalır; diğer diller kendi kurallarını kullanır.

## 3. Komutlar

Asıl adlar İngilizce ve her dilde aynı; **Türkçe adlar kaldırılır** (takma ad yok). Menüde
komutun açıklaması kullanıcının dilinde görünür; arama hem adda hem açıklamada yapılır (Türkçe
kullanıcı "zar" yazınca açıklaması "Zar at" olan `/dice` bulunur).

Eski (3.x) uygulamalar sunucu komutlarının listesini sunucudan aldığı için onlarda da yeni
adlar görünür ve çalışır; yalnız eski uygulamaya gömülü istemci komutları (`/katıl` gibi)
eski sürümde Türkçe kalır.

### Sunucu komutları

| Eski | Yeni | Seçenekler (eski → yeni) |
|---|---|---|
| /zar | **/dice** | yüz → `sides` |
| /yazıtura | **/coinflip** | — |
| /anket | **/poll** | soru → `question`, seçenekler → `options` |
| /oyun | **/game** | tür → `game`, kişi → `user` |
| /radyo | **/radio** | — |
| /etkinlik | **/events** | — |
| /hatırlat | **/remind** | süre → `in`, metin → `text` |
| /durum | **/status** | metin → `text` |
| /me | /me | eylem → `action` |
| /shrug | /shrug | metin → `text` |
| /tableflip | /tableflip | — |
| /kurallar | **/rules** | — |
| /kalıp | **/snippet** | ad → `name` |
| /yardım | **/help** | komut → `command` |
| /at | **/kick** | kişi → `user`, gerekçe → `reason` |
| /yasakla | **/ban** | kişi → `user`, süre → `duration`, gerekçe → `reason` |
| /sustur | **/mute** | kişi → `user`, süre → `duration` |
| /yavaşmod | **/slowmode** | saniye → `seconds` |
| /temizle | **/clear** | sayı → `count` |
| /konu | **/topic** | metin → `text` |
| /duyuru | **/announce** | metin → `text` |

Süreler: `10m`, `2h`, `1d`, `1w` (dakika, saat, gün, hafta). Değer biçimi olduğu için eski
Türkçe kısaltmalar (`10dk`, `2sa`, `1g`, `1hf`) da kabul edilir; ipuçlarında İngilizcesi görünür.

### Uygulama komutları

| Eski | Yeni |
|---|---|
| /katıl | **/join** |
| /ayrıl | **/leave** |
| /mesaj | **/msg** |
| /uzakta | **/away** |
| /döndüm | **/back** |
| /kanallar | **/list** |
| /kim | **/whois** |
| /tema | **/theme** |
| /np | /np |
| (5.3) | /vip, /devip |

IRC ağlarında zaten İngilizce IRC komutları geçer; değişmez (`/leave` IRC'de `PART` olarak gider, `/part` da IRC komutu olarak çalışmaya devam eder).

### Hazır bot (mağaza) komutları

Karar 0053 Ek 2: bunlar da İngilizce; Türkçe takma ad yok. Kurulu botlar şema 34'te yeni
adlara geçer (panelin komut başına ayarları `c:<bot>:<ad>` da taşınır), sunucu açılırken
açıklamalarını yeniden kaydeder. Ayrıntı: [BOT-MAGAZASI.md](BOT-MAGAZASI.md) §1.0.

| Eski | Yeni | Seçenekler (eski → yeni) |
|---|---|---|
| /seviye | **/level** | kişi → `user` |
| /sıralama | **/leaderboard** | — |
| /besleme | **/feeds** | — |
| /duyurular | **/scheduled** | — |
| /çekiliş | **/giveaway** | ödül → `prize`, süre → `duration`, kazanan → `winners` |
| /kura | **/pick** | seçenekler → `options`, adet → `count` |
| /takım | **/teams** | kişiler → `people`, sayı → `count` |
| /uyar | **/warn** | kişi → `user`, gerekçe → `reason` |
| /uyarılar | **/warnings** | kişi → `user` |
| /uyarısil | **/unwarn** | kişi → `user`, hepsi → `all` |
| /istatistik | **/stats** | — |
| /üye | **/member** | kişi → `user` |

Botların kaydettiği komutlar botun kendi adlarıdır; bot API'si açıklamalar için isteğe bağlı
dil başına metin alabilir (`description_i18n: {"en": "...", "de": "..."}`).

## 4. Protokol

- **Dil bildirimi:** `hello` / `auth` isteğinde `locale` (BCP 47, ör. `tr`, `en`, `de`,
  `az`, `ar`). Hesapta `users.locale` saklanır (`account.update {locale}`); e-posta ve telefon
  bildirimleri bu dilde gider.
- **Sunucu metni bağlantının dilinde kurar.** Her bağlantının dili bilindiği için sunucu,
  kullanıcıya giden her cümleyi (hata, sistem satırı, komut açıklaması, `/help` çıktısı,
  e-posta, push) o dilde kurar. Uygulamanın bu metinler için ayrıca çeviri tutmasına gerek
  kalmaz; uygulama ile sunucu birbirinden bağımsız çevrilir.
- **Hatalar:** `{code, msg, key, args}`. `msg` bağlantının dilinde; `key` ve `args` bilgi için
  (ör. `error.slowmode`, `{"seconds": 12}`).
- **Sistem satırları:** veritabanında `extra.i18n = {key, args}` olarak saklanır; `text`
  alanına sunucu varsayılan dilinde (Türkçe) metin yazılır (arama, dışa aktarma, eski veriler).
  Mesaj bir bağlantıya gönderilirken (canlı olay ve geçmiş) `text` o bağlantının dilinde
  yeniden kurulur; aynı kanalda herkes kendi dilini görür. Canlı olaylar dil başına bir kez
  hazırlanır (alıcılar dile göre gruplanır).
- **Komut listesi:** `command.list` her komut için `description` (bağlantı dilinde) ve
  `description_key`; seçenekler için de aynısı.
- **Sunucu ayarındaki metinler** (sunucu adı, kurallar, kanal konusu) kullanıcı içeriğidir,
  çevrilmez.

## 5. Dosyalar ve araçlar

Tek anahtar ağacı, her katmanın kendi dosyası:

| Katman | Biçim | Yer |
|---|---|---|
| Uygulama (Flutter) | ARB, `gen-l10n` (ICU) | `app/lib/l10n/app_tr.arb`, `app_en.arb` |
| Sunucu (hata, sistem satırı, e-posta, push) | JSON (ICU iletileri) | `crates/magnupd/locales/tr.json`, `en.json` |
| Panel | JSON, panel JS içindeki küçük `t()` | `crates/magnupd/web/locales/tr.json`, `en.json` |
| Site | mevcut iki dilli yapı | `site/` |

- **Anahtar adları:** `alan.konu.ayrıntı`, İngilizce, ör. `inbox.tab.messages`,
  `error.rate_limited`, `system.member_kicked`, `cmd.ban.description`.
- Sunucunun ürettiği metinler (`error.*`, `system.*`, `cmd.*`, `mail.*`, `push.*`) yalnız
  sunucu dosyasında; uygulama dosyası yalnız arayüz metinlerini tutar. Bir **denetim betiği** (`tools/i18n-check.py`) eksik/fazla
  anahtarı, tutmayan yer tutucuyu, kullanılmayan anahtarı bulur; testlerde çalışır.
- Kaynak dil **İngilizce** (çevirmenler İngilizceden çevirir), ilk eksiksiz dil Türkçe.
- Dosya yapısı Weblate'e uygun (dil başına tek dosya, ARB/JSON); bağlantı kaynak deposu
  herkese açılınca kurulur.

## 6. Dil seçimi

- İlk açılışta cihaz dili; desteklenmiyorsa İngilizce.
- Ayarlar → Dil: liste her dilin kendi adıyla (Türkçe, English, Deutsch…). Değişiklik
  uygulamayı yeniden başlatmadan uygulanır ve sunucuya `account.update {locale}` gider.
- Panel tarayıcı diline göre açılır, sağ üstte dil seçimi.

## 7. Uygulama sırası (bu sürüm)

1. Altyapı: ARB + gen-l10n, sunucu çeviri yükleyici (derlemeye gömülü), panel `t()`,
   denetim betiği, `locale` protokolü.
2. Komutların İngilizceye geçmesi (sunucu + uygulama + belgeler + testler).
3. Sunucu metinlerinin anahtara geçmesi (hatalar, sistem satırları, e-posta, push).
4. Uygulama ve panel metinlerinin dosyalara taşınması (ekran ekran), İngilizce çeviri.
5. Sağdan sola denemesi (sahte bir RTL dil ile ekran görüntüsü denetimi), uzun metin denemesi
   (Almanca gibi uzun dillerde taşma).

## 8. Uygulama notları (sunucu ve panel, tur 20 D1)

- **Çeviri motoru:** `crates/magnupd/src/i18n.rs`. Bağımlılık eklenmedi: ICU MessageFormat'ın
  kullandığımız alt kümesi (`{ad}`, `{n, number}`, `{n, plural, …}`, `{x, select, …}`, `#`,
  ICU kesme işareti kuralları) ve CLDR çoğul kuralları (tr, az, en, de, ru, uk, ar, fa)
  modülde, testleriyle. Gerekçe: ICU4X (`icu_plurals`) bir düzine crate ve veri getiriyor;
  Rust'ta küçük ve bakımlı bir ICU MessageFormat crate'i yok; bu sekiz dilin tam sayı
  kuralları birkaç satır. Sayılar dilin biçimiyle gruplanır (`1.240`, `1,240`, `1 240`).
- **Ertelenmiş metin:** kod çoğu yerde metni kimin okuyacağını bilmez (kanal olayı farklı
  dillerdeki kişilere gider). `tx!("anahtar", ad = değer)` anahtarı ve argümanları Unicode
  "karakter olmayan" işaretler (U+FDD0…U+FDD2) arasına yazar; metni gönderen yer onu okuyanın
  dilinde kurar: hub her çerçeveyi dil başına bir kez (`i18n::Frames`), bağlantıya giden
  cevaplar o bağlantının dilinde, HTTP cevapları (panel) `X-Magnup-Locale` / çerez /
  `Accept-Language` ile, e-posta ve push hesabın dilinde. İstemciden gelen metinlerdeki bu
  işaretler silinir (ham ya da `\uFDD0` kaçışıyla); kimse sunucuya metin kurduramaz.
- **Sistem satırları:** `db::insert_message_extra` işaretli bir metni Türkçe kurup `text`
  sütununa yazar, anahtarı `extra.i18n`'e koyar; `message_proto` gönderirken metni yeniden
  işaretli yapar, hub da okuyanın dilinde kurar. Böylece geçmiş, arama, sabitlenenler ve
  canlı olaylar aynı yoldan geçer.
- **Dil seçimi:** bağlantı dili `auth.*`/`hello` `locale` → `users.locale` (şema 33) →
  varsayılan Türkçe; bot hesapları İngilizce. Hesabın dili yoksa ilk görülen dil hesabın dili
  olur (e-posta ve bildirimler için). Katalogu olmayan dil (ör. `de`) İngilizceye düşer.
- **Komutlar:** yerleşik komutların açıklamaları `cmd.<ad>.description`,
  `cmd.<ad>.opt.<seçenek>`; `group` artık çevrilmiş etiket, `group_key` sabit anahtar.
  Panelin `b:<eski ad>` ayarları şema 33'te yeni adlara taşınır. Botlar yerleşik bir adı
  kaydedebilir (eskiden `conflict`): 3.x botlarının `help`, `poll` gibi İngilizce adları
  yükseltmede kırılmasın diye; listede `ad (Bot)` görünür.
- **Panel:** `web/locales/{en,tr}.json`; sunucu seçilen dilin iletilerini (İngilizce ve
  Türkçe yedekleriyle birleşik) sayfaya `window.I18N` olarak gömer, böylece panel ilk
  karede doğru dilde açılır. Panelde küçük bir `t()` ve ICU biçimleyici var (çoğul için
  tarayıcının `Intl.PluralRules`'u). Sağ üst/kenar çubuğunda dil menüsü; seçim çerez ve
  `localStorage` ile hatırlanır. `<html lang dir>` sunucuda yazılır (`ar`, `fa` için `rtl`).
- **Denetim:** `python3 tools/i18n-check.py` (yalnız standart kitaplık), tek betik: sunucu
  ve panel JSON'u ile uygulamanın ARB dosyaları. Eksik/fazla anahtar, yer tutucu
  uyuşmazlığı, ICU sözdizimi, kodda kullanılıp dosyada olmayan ve hiç kullanılmayan
  anahtarlar; ARB'de ayrıca camelCase anahtar, `@@locale`, `@anahtar.placeholders` ve
  Dart kodunda kalan Türkçe metin (§9). `cargo test` içinde `i18n::tests::checker_passes`
  çalıştırır (python3 yoksa atlar). Yeni bir JSON kaynağı için betiğin başındaki `SOURCES`
  listesine bir giriş yeter. (D1 ve D2'nin iki ayrı betiği D3'te birleşti.)
- **D3'te tamamlananlar:** `voice.rs` hataları ve arama kaydı satırları (`call.log.*`, her
  çeviri 📞 ile başlar: `db::has_written_to` bu önekle ayırır); mağaza botları (`store.*`,
  `scope.*`: komut açıklamaları, kartlar, cevaplar, panel formu; komut adları İngilizce,
  yukarıdaki tablo); sunucu dizini ve topluluk kataloğu (`directory.err.*`, `catalog.*`,
  şikâyet nedenleri, katalog durumları); Lua çalışma hataları (`script.lua.*`,
  `script.host.*`; Lua'nın `script:3:` öneki "Satır 3:" olur); AzuraCast kancası
  (`hook.radio.*`), DNS kayıt yardımı (`dns.*`), turnuva gerekçeleri, posta durumu, web
  uygulamasının yanlış köken cevabı, veri dışa aktarma BENİ-OKU'su (hesabın dilinde; içindeki
  dosya adları her dilde aynı). Panelde kalan Türkçe metinler (sayfa açıklamaları,
  erişilebilirlik etiketleri, Lua örnek betiği, karşılama yer tutucuları `{user}`/`{server}`/
  `{channel}`) `t()`'ye taşındı; D1'in otomatik geçişinde `t()`'yi gölgeleyen yerel `t`
  değişkenleri (oyun masaları, turnuvalar, kalıplar, istatistik, yüklemeler) `tv` oldu.
- **Uzak sunucu hataları:** dizin ve katalog hataları `{error, code, key, args}` döner;
  dizine bağlanan sunucu bildiği bir `key` gelirse metni kendi panelinin dilinde kurar.
- **Web kancaları:** dışarıdan gelen gövdedeki işaret karakterleri ayrıştırmadan önce
  silinir (kancalar yalnız kendi `tx!` metinlerini ekler).
- **Arama bildirimleri (push):** arama push'u metin taşımaz (`{type, call_id, from,
  from_name, video, server}`); metni telefon kurar: Android bildirimi `strings.xml`
  (`values/`, `values-tr/`) ve uygulamanın seçili dili (`AppLocale`), mesaj push'ları hâlâ
  hesabın dilinde (`users.locale`) sunucuda kurulur.
- **Türkçe kalanlar (bilerek):** komut satırı (`magnupd` CLI) ve sunucu günlüğü; yerleşik rol
  adları (Moderatör, Yönetici) ve varsayılan karşılama metni gibi kullanıcının sonradan
  değiştirebileceği veriler; `#yakındakiler` kanal adı ve konusu; panelin bilgi yarışması
  örnek CSV'si (içerik). Bot, e2ee ve etkileşim (interaction) geliştirici doğrulama hataları
  İngilizce kalır (kataloga alınmadı: yalnız geliştiriciler görür).

## 9. Uygulamada uygulama notları (Flutter, D2)

- **Dosyalar:** `app/l10n.yaml`, `app/lib/l10n/app_en.arb` (kaynak, açıklama ve yer tutucu
  türleri burada), `app_tr.arb`. `flutter pub get` ve her derleme `gen-l10n` ile
  `app_localizations*.dart` üretir; üretilen dosyalar depoda değil (`.gitignore`).
- **Anahtar adları:** gen-l10n anahtarın Dart adı olmasını istediği için §5'teki
  `alan.konu.ayrıntı` yerine alan önekli camelCase: `inboxTabMessages`, `settingsTitle`,
  `cmdJoinDesc`. Ortak metinler `common…` (`commonCancel`, `commonClose`), süreler `dur…`
  (`durMinutes` ICU çoğullu), tarihler `monthName`/`weekdayShort` (select).
- **Koddan erişim:** her yerde global `l10n` (`lib/l10n/l10n.dart`):
  `Text(l10n.settingsTitle)`, `l10n.durMinutes(5)`. BuildContext gerekmez; çekirdek sınıflar
  (bildirim metni, olay satırı) da kullanır. Dil değişince MaterialApp bütün ağacı yeniden
  çizer (`main.dart` → `_repaintSoon`). Bu yüzden metin `static final`/üst düzey `final`
  içinde saklanmaz: liste ve haritalar getter olur (`List<…> get magnupPages => […]`).
- **Dil seçimi:** `AppState.localeTag` (`ui_prefs.json` → `locale`; boş = cihaz). Ekranda dil
  değişince `AppState.localeApplied()` bağlı her Magnup sunucusuna `account.update {locale}`
  gönderir ve komut listesi önbelleğini boşaltır. `ready` sonrası hesabın dili uygulamanınkinden
  farklıysa da gönderilir. Web istemcisi `hello` ve `auth.resume` içinde `locale` yollar; Dart
  tarafındaki bütün `auth.*` istekleri de. Masaüstü/Android'de `hello` Rust çekirdeğinden
  gider: uygulama açılışta ve dil değişince FFI `set_locale` komutunu çağırır, çekirdek sonraki
  her `hello` ve `auth.resume` içine `locale` koyar (D3). Açık bağlantılara dil değişikliği
  yine `account.update` ile gider.
- **Sunucunun metinleri çevrilmez:** 4.0 sunucusunun hata `msg`'si (`key` ile birlikte gelir)
  olduğu gibi gösterilir; eski sunucuların İngilizce iletileri koddan çevrilir
  (`magnupErrorText`).
- **Türkçe özel durumlar:** yalnız `L10n.isTurkish` yolunda: gelen kutusu başlığındaki bulunma
  eki (`turkishLocative`), yazma kutusundaki yönelme eki (`dativeOf`), güvenlik numarasındaki
  "de/da" (`_deDa`). Diğer diller ICU cümlesiyle kurulur; cümle içindeki adlar işaretlerle
  bölünüp kalın yazılır (`inboxGroupTitle`, `/dice` kullanan satırı).
- **Yeni metin eklemek:** `app_en.arb`'ye anahtar + İngilizce (yer tutucu varsa `@anahtar`
  içinde `placeholders` ve tür: sayılar `int`/`num`, diğerleri `Object?`), `app_tr.arb`'ye
  Türkçesi; kodda `l10n.anahtar`. Çoğul: `{count, plural, =1{1 message} other{{count} messages}}`
  (Türkçe çoğunlukla `{count} mesaj`). Ardından `python3 tools/i18n-check.py`.
- **Yeni dil eklemek:** `app_<kod>.arb` (`@@locale`, `languageName` o dilin kendi adıyla),
  bütün anahtarlar çevrilir; `flutter gen-l10n`. Dil listesi ve `supportedLocales`
  kendiliğinden genişler. Sağdan sola diller (`ar`, `fa`) için ek iş yok: düzenler yöne bağlı.
  Rusça/Ukraynaca/Arapça için çoğullarda `few`/`many`/`zero` durumları eklenir.
- **Sağdan sola:** `EdgeInsetsDirectional`, `AlignmentDirectional`, `PositionedDirectional`,
  `TextAlign.start/end`. Oyun tahtaları (satranç, tavla, okey ıstakası, kâğıt masası) fiziksel
  kalır, aynalanmaz.
- **Testler:** `test/flutter_test_config.dart` eski testleri Türkçe çalıştırır; dil testi
  isteyen `L10n.set(Locale('en'))` der. `test/l10n_layout_test.dart` ana ekranları sağdan sola
  ve %40 uzun metinle (telefon, masaüstü) taşmadan kurar. Uzun metin sınıfı
  `test/l10n_pseudo.dart` üretilir: `python3 tools/i18n-pseudo.py` (eskise yeni anahtarlar
  İngilizce kalır, derleme bozulmaz).
- **Denetim:** `tools/i18n-check.py`: anahtar eşliği, yer tutucu, ICU, kullanılmayan anahtar ve
  kodda kalan Türkçe metin. Bilerek kalan Türkçe veri satırlarına `i18n-ignore` yorumu ya da
  `// i18n-ignore-start` … `// i18n-ignore-end`; bekleyen yerler `tools/i18n-allow.txt`.
- **D3:** görüşme metinleri (`voice.dart`, `voice_ui.dart`, push durumu `mobile.dart`, bire
  bir arama `magnup_ops.dart`, tam ekran arama izni satırı) ARB'de (`voice…`, `call…`,
  `pushStatus…`). `tools/i18n-allow.txt` yalnız bilerek iki dilli satırı tutar.
- **Rust çekirdeğinin bildirimleri:** `CoreEventKind::Notice {buffer, text, key, args,
  error}` (`magnup-core/src/notice.rs`): `key` (`usage`, `unknown_command`, `no_window`,
  `need_channel`, `not_connected`, `ignore_empty`, `ignore_list`, `ignored`,
  `already_ignored`, `unignored`, `not_ignored`, `save_failed`, `bad_line`,
  `connect_failed`) ve `args`; `text` İngilizce yedek (CLI için), `error` kırmızı satır.
  `parse_input`'un `Error` girdisi de `{key, args}`. Uygulama `coreNoticeText` ile ARB'den
  kurar; Türkçe önek eşleştirmesi kalktı. Kullanım örnekleri İngilizce sözdizimiyle gelir
  (`/join #channel [key]`).
- **Arka plandaki bildirimler:** uygulama kapalıyken push'u işleyen izolat Ayarlar'da seçilen
  dili `ui_prefs.json`'dan okur (`applySavedLocale`); Android'in kendi metinleri için seçim
  `magnup/android` kanalının `locale` yöntemiyle `SharedPreferences`'a yazılır
  (`AppLocale.kt`), boşsa cihaz dili. Bildirim kanallarının adları dil değişince güncellenir.
