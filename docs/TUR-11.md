# Tur 11: kalan özellikler (1.3.0)

Tarih: 2026-12-19 · Karar: [0043](kararlar/0043-tur-11-kapsami.md) · Durum: Tamamlandı (1.3.0)

Proje sahibinin sözü: "kalan özellikleride eklemeye başlayalım". Seçilenlerin hepsi tek
sürümde teslim edildi.

## Topluluk

| Özellik | Ne yapıldı | Nerede |
|---|---|---|
| Ana sayfa | Sunucu özeti: seste kimler var, yaklaşan etkinlikler, son duyurular, çevrimiçi kişiler, açık oyun masaları, gelen kutusu bandı | Üst sekme "Ana Sayfa", kenar çubuğundaki simge kutuları |
| Mesaj kutusu | Beni anan / yanıtlayan / dizimdeki yanıtlar / özel mesajlar tek listede; filtre çipleri; açınca okundu | Üstteki gelen kutusu simgesi (rozetli), "Gelen" |
| Etkinlikler | Başlık, açıklama, tarih ve saat (24 saat), süre, yer (kanal ya da sesli oda); Katılıyorum / Belki / Katılmıyorum; 15 dk önce hatırlatma (özel mesaj + telefon bildirimi); düzenle, iptal, sil | Üst sekme "Etkinlikler" |
| Radyo | Yönetici istasyon ekler (AzuraCast "şu an çalan" kendiliğinden bulunur); herkes dinler, ses düzeyi; kenar çubuğunda radyo bandı | Üst sekme "Radyo" (istasyon varsa) |
| Kurallar ve duyurular | Kurallar sayfası; salt okunur kanallar duyuru sayfasında | Simge kutuları |
| Üye listesi filtreleri | Yalnızca çevrimiçi, role göre (IRC'de op/voice grupları), filtreyi temizle | Üye listesinin üstü |
| Görüntülü Odalar sekmesi | Kaldırıldı (kamera sesli odalarda) | — |

## Oyunlar

Ayrıntı: [OYUN-API.md](OYUN-API.md).

- **Hakem sunucuda.** Kurallar, sıra ve gizli bilgi `magnupd`'de; uygulama çizer ve önerir.
- **Yerleşik oyunlar:** Tavla (mars, kırık, toplama, büyük zar kuralı), Satranç (tam kurallar,
  beraberlik teklifi, terfi), Okey (106 taş, gösterge, sahte okey, 12-13-1, 7 çift, çifte ve
  okey atarak ×2; eksik koltuklara bilgisayar), XOX, Taş Kağıt Makas, Zar, Bilgi Yarışması
  (120 Türkçe soru, 6 kategori).
- **Nerede:** lobi (Oyunlar sekmesi), kanalda davet kartıyla, özel mesajda ("Oyuna davet et"),
  sesli odada (ses çubuğundaki oyun düğmesi). İzleyici olunabilir; rövanş; skor tablosu;
  "Hızlı oyna" boş yeri olan masaya oturtur ya da yenisini açar.
- **Dış geliştiriciler:** oyun botu (hakem) protokolü, `/ws/game` ve bilet, tarayıcı SDK'sı
  (`/sdk/magnup-oyun.js`), çalışan örnek: `oyun-sdk/ornek/dort-tas/`. Web uygulamasında oyun
  sayfası pencerenin içinde, masaüstü ve Android'de tarayıcıda açılır.

## Altyapı ve güvenlik

| Özellik | Ne yapıldı |
|---|---|
| Zayıf bağlantıda kalite | Simulcast: kamera üç (l/m/h), ekran iki katman (l/h). Sunucu her izleyicinin bant genişliğini ölçer (TWCC) ve resmi ne büyüklükte gösterdiğini öğrenir (`voice.layers`); uygun katmanı iletir. Anahtar karede geçiş, zaman damgaları kesintisiz. Denendi: küçük kutuda 320×180, büyütünce 640×360 → 1280×720; ekranda 960×540 → 1920×1080. |
| IRC'de avatar | Resim chat.magnup.com'a yüklenir (hesapsız, adres başına saatte 20), IRC'de yalnızca kimliği gider: `+magnup.com/avatar` etiketi, etiket yoksa CTCP `MAGNUPPROFILE` (yalnız özelden yazana, 5 sn'de bir). Profil sayfasında "IRC ağlarında da paylaş" anahtarı; üye menüsünde "Profil resmini şikâyet et". |
| Özel mesajlarda uçtan uca şifreleme | X25519 + HKDF + AES-256-GCM; kurtarma şifresi (Argon2id) ile yeni cihazda eski mesajlar açılır. Kilit simgesi, kurulum/kilit açma bandı, Ayarlar → Gizlilik. Ayrıntı: [SIFRELEME.md](SIFRELEME.md). |
| Yerel geçmiş şifreleme | Masaüstündeki IRC geçmişi AES-256-GCM ile şifreli; anahtar sistemin anahtarlığında. Eski düz satırlar ilk açılışta şifrelenir, dosyada düz kopya kalmaz. Anahtarlık yoksa eskisi gibi şifresiz (Ayarlar'da yazar). |

## Sınırlar ve sonraya kalanlar

- Şifreli özel mesajlardaki **dosya, resim ve sesli mesajlar şifrelenmez** (metin ve
  düzenlemeler şifreli). İleri gizlilik ve anahtar doğrulama da yok. SIFRELEME.md'de açıkça
  yazıyor; ACIK-SORULAR'a eklendi.
- **Android'de simulcast kapalı:** flutter_webrtc'nin Android kodlayıcısı güvenilir değil;
  telefondan gelen görüntü tek katman (izleyiciler yine görür).
- Dış oyunlar masaüstü/Android uygulamasında tarayıcıda açılır (uygulama içinde değil).
- Bot yeniden başlarsa dış oyunun sürmekte olan masaları kaybolur (bot `game.reject` ile söyler).

## Sunucuda yapılacak (chat.magnup.com)

1. `./magnup-guncelle.sh` ile 1.3.0'a geçin (veritabanı 11 → 13 kendiliğinden).
2. Yönetim paneli → Ayarlar → **"IRC'deki Magnup kullanıcılarının profil resimlerini sakla"**
   kutusunu işaretleyip kaydedin. (Kapalıyken IRC avatar paylaşımı çalışmaz.)
3. İsterseniz uygulamada Radyo sayfasındaki istasyonlar düğmesinden yayın ekleyin (sunucu yönetme izni gerekir).

## Denemeler

- Rust: tüm workspace testleri ve clippy temiz. Yeni testler: gelen kutusu, etkinlikler,
  radyo, oyunlar (13 kural testi + uçtan uca masa/dış oyun/bilet/çekilme/red), IRC avatar
  deposu, şifreli mesajlar, geçmiş şifreleme, IRC etiket uçtan uca.
- Tarayıcıda iki kullanıcıyla (Playwright): tavla, okey (bilgisayarlarla), satranç, XOX
  (özel mesaj davet kartından), Dört Taş (dış oyun: bot + sayfa), simulcast ölçümleri,
  şifreli özel mesaj ve yeni cihazda kurtarma şifresiyle açma.
