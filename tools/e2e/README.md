# Uçtan uca medya testleri (gerçek Chrome, gerçek libwebrtc)

Bu klasör, Magnup'ın sesli/görüntülü görüşmelerini **gerçek bir tarayıcıyla** ölçer: yerel bir
`magnupd` başlatılır, başsız (headless) Google Chrome sayfaları uygulamanın yaptığı gibi bağlanır
(magnup/1 WebSocket + RTCPeerConnection), sahte kamera ve mikrofonla gerçek ses ve görüntü gönderir,
her saniye `getStats` toplanır ve sonuçlar sayıya dökülür. Yöntem, senaryolar ve ölçülen sayılar:
[docs/MEDYA-TESTLERI.md](../../docs/MEDYA-TESTLERI.md).

## Gerekenler

- `magnupd` derlemesi (hata ayıklama derlemesi yeter): `cargo build -p magnupd`
- Google Chrome (ya da Chrome for Testing): varsayılan `/usr/bin/google-chrome`, başka yer için `--chrome`
- Python 3.10+ ve paketleri: `pip install playwright websocket-client numpy scipy`
  (Playwright'ın kendi tarayıcısı gerekmez, sistemdeki Chrome kullanılır)
- Gerçek web uygulaması senaryosu (`webui_call`) için Flutter web derlemesi:
  `cd app && flutter build web --release --no-wasm-dry-run` → `app/build/web`
  (ya da yayın paketindeki `magnupd-web-*.tar.gz` açılır)

`tc`/`netem` gerekmez: ağ bozulması `relay.py` ile yapılır (aşağıda).

## Çalıştırma

```bash
python3 tools/e2e/run.py --list                       # senaryolar
python3 tools/e2e/run.py                              # hepsi (webui_call --web olmadan atlanır)
python3 tools/e2e/run.py call_voice loss5 blackout    # bazıları
python3 tools/e2e/run.py webui_call --web app/build/web
python3 tools/e2e/run.py webui_notify --web app/build/web
python3 tools/e2e/run.py loss5 --magnupd /yol/magnupd --secs 30 --out sonuc.json
```

Seçenekler: `--magnupd` (yoksa `$CARGO_TARGET_DIR/debug/magnupd`, sonra `target/debug/magnupd`),
`--web`, `--chrome`, `--secs` (ölçüm penceresi, varsayılan 20 s), `--out` (JSON sonuç), `--keep`
(çalışma klasörü silinmez: `magnupd.log`, ekran görüntüleri, ham istatistik), `--headful`.

Her senaryonun sonucu ekrana ve `--out` dosyasına JSON olarak yazılır. `_load`, ölçüm sırasındaki
makine yüküdür: yük yüksekken (paylaşılan 2 çekirdek gibi) ses ölçümleri işlemci yüzünden bozulabilir;
böyle bir sonuç tekrar alınmalı. Ölçerken `nice -n -10` ile çalıştırmak gürültüyü azaltır.

Yeni ve eski sunucuyu karşılaştırmak için aynı senaryolar iki `--magnupd` ile çalıştırılır.

### Üretim topolojisi (`--proxy`)

`--proxy`: `magnupd` resmi sunucudaki gibi `tls.mode = "proxy"` ve `https://` `public_url` ile, önünde
TLS'i sonlandıran **Caddy** (`tls internal`); medya geri döngü değil makinenin ağ adresinde. Sayfalar
HTTPS'ten açılır (sertifika hatası yok sayılır). `caddy` gerekir.

### Site balonundan görüşme (`widget_call.py`)

Temsilci ile başka bir sitedeki ziyaretçi gerçek Chrome'da birbirini duyar ve görür; susturma, kamera,
kopan bağlantı, ziyaretçinin isteği ve kimsenin olmaması da denenir: `python3 tools/e2e/widget_call.py`.

### Android (`android_call.py`)

Gerçek Android uygulaması (emülatör ya da `adb` ile bağlı telefon) Chrome'la arar ve aranır, ses iki
yönde ölçülür. Uygulama `app/integration_test/android_call_e2e.dart` giriş noktasıyla derlenir. CI:
`.github/workflows/android-e2e.yml`. Ayrıntılar ve durumlar: [docs/SES-SORUNU-4-2-3.md](../../docs/SES-SORUNU-4-2-3.md).

## Parçalar

| Dosya | Ne yapar |
|---|---|
| `run.py` | Sunucuyu geçici klasörle başlatır, hesapları açar (`auth.register` + `magnupd user verify`), Chrome'u açar, senaryoları çalıştırır, sayıları hesaplar |
| `client/client.js` | Asgari Magnup ses istemcisi: `app/lib/core/voice.dart` ile aynı akış (`voice.join` caps `queue`, sırayla mikrofon/kamera/ekran/ekran sesi hatları, kamera ve ekranda simulcast, `voice.offer` etiketleri, sunucu tekliflerine sırayla cevap, Opus DTX, `replaceTrack` ile kamera, `voice.layers`), saniyede bir `getStats` |
| `client/p2p.js` | Karşılaştırma ölçümü: sunucusuz, iki tarayıcı arasında aynı bozuk ağda (Opus / Opus+RED) |
| `relay.py` | Bir katılımcının medya yoluna giren UDP aktarıcı: kayıp (rastgele ya da ardışık), gecikme, titreşim, sıra bozma, bant sınırı (200 ms kuyruklu), kesinti; RTP başlıklarından yük türü başına paket sayısı/boyutu |
| `speech.py` | Sahte mikrofon için konuşmaya benzer sinyal (hece, vurgu, duraklama): DTX ve titreşim tamponu gerçek konuşmadaki gibi çalışır |
| `android_call.py` | Android uygulamasıyla arama: sunucu, Chrome, `adb`; uygulamanın ayarlarını verir, istatistiklerini toplar, iki yönde sesi denetler (`in`/`out`/`inbg`, `telecom`/`plain`, `kill`) |
| `webui.py` | Gerçek Flutter web uygulaması: giriş, gelen arama kartı (telefon 390 px ve masaüstü genişliğinde ekran görüntüsü), Yanıtla düğmesine tıklama, ses gerçekten çalıyor mu (uygulamanın kendi RTCPeerConnection'ı izlenir), reddetme, arayanın vazgeçmesi |
| `webui_notify.py` | Gerçek web uygulaması arka plan sekmesinde (sekme gizli/odaksız gösterilir): yüklemede izin sorulmaz, izin şeridi, arama bildirimi Cevapla/Reddet ile, sekmenin çalması, başlığın ve simgenin yanıp sönmesi, aramayla birlikte kalkması, mesaj bildirimi ve başlıktaki sayı, tıklamanın konuşmayı açması, Cevapla; servis çalışanına DevTools ile push verilerek Web Push bildirimleri ([docs/BILDIRIMLER-4-2-3.md](../../docs/BILDIRIMLER-4-2-3.md)) |

### Bozulma nasıl yapılıyor?

Test istemcisi sunucunun cevabındaki aday (candidate) portunu `relay.py`'nin portuyla değiştirir
(`portMap`); o katılımcının bütün paketleri (STUN, DTLS, RTP, RTCP) aktarıcıdan geçer. Aktarıcı her
yön için ayrı ayar alır ve çalışırken değiştirilebilir (`{"both": {"loss": 0.05}}`,
`{"blackout": 3}`). TCP yolu (`tcp_only`) ve TURN (`turn_udp`, `turn_tcp`) bozulmasız ölçülür.

## Ölçütler (geçme sınırları)

| Ne | Sınır |
|---|---|
| Ses, temiz ağ | gizleme (concealment) < %0,5, en kötü saniye < %5, görüntüde donma yok |
| Ses, %5 rastgele kayıp | gizleme < %2 |
| Ses, %10 rastgele kayıp | gizleme < %3 |
| Titreşim 40–100 ms | gizleme < %1, tampon gecikmesi < 150 ms |
| 3 s kesinti | görüşme düşmez, ses 2 s içinde döner, görüntü kesinti bitince 2 s içinde döner |
| 12 s kesinti | görüşme düşmez (ICE yeniden başlatma), ses 2 s içinde döner |
| Görüntü, kısıtsız | donma > 500 ms yok, görüşme başında ilk 8 s'de donma yok |
| 300 kbit/s bağlantı | ses kesilmez (gizleme < %1); görüntü durabilir |
| Sessize alma | karşı taraf her açıp kapamada uydurma ses duymaz (gizleme < %1) |

"Gizleme" (concealment): dinleyicinin titreşim tamponunun eksik paket yerine uydurduğu ses
(`concealedSamples - silentConcealedSamples`) / alınan toplam örnek. Robotik/kesik sesin ölçüsüdür.

## Destek merkezi (gerçek tarayıcıda)

```bash
python3 tools/e2e/widget_chat.py --shots /tmp/balon        # site balonu: dosya, yazıyor, görüldü, form, yardım, imzalı kimlik
python3 tools/e2e/widget_call.py                           # balondan görüşme
python3 tools/e2e/webui_support.py --shots /tmp/destek     # gerçek web uygulaması: arama, dosya, yanıt, kısayollar
python3 tools/e2e/screen_share.py pages scroll still_detail  # gerçek sekme paylaşımı: izleyen ne kadar geride (docs/MEDYA-TESTLERI.md §7)
python3 tools/e2e/panel_bots.py --shots /tmp/panel-bots     # panelden bot ve webhook adını değiştirme
python3 tools/e2e/panel_guests.py --shots /tmp/panel-misafir  # panelin Misafirler sayfası (5.2)
python3 tools/e2e/webui_guest.py --shots /tmp/misafir      # misafir: bağlantı, kapı, sohbet, ses, masa, düğme, hesap açma
python3 tools/e2e/webui_table.py --shots /tmp/masa         # masa bağlantısı: paylaş, üye oturur, giriş yapıp oturur, misafir, oyun ortasında, VIP listesi
python3 tools/e2e/panel_mail_users.py --shots /tmp/pm      # panel: üç mail tasarımı, kullanıcı düzenleme
python3 tools/e2e/order_sample.py                          # docs/SIPARIS-ENTEGRASYONU.md örneği gerçek sunucuya karşı (node gerekir)
python3 tools/e2e/panel_support.py --shots /tmp/panel       # panelden açma, kapama, köprüler (yeniden başlatmayla)
```

Hepsi kendi `magnupd`'sini başlatır (`target/debug/magnupd`); `webui_support.py` ve `webui_guest.py` için `app/build/web` gerekir.
