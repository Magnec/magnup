# Tur 7: görüntü, arama ve topluluk özellikleri (0.9.0)

Karar: [0037](kararlar/0037-tur-7-kapsami.md). Platform: Linux.

## Sıra
İşler küçükten büyüğe, her biri kendi testleriyle bitirilerek yapılır.

| # | İş | Durum |
| --- | --- | --- |
| 1 | Eski mesajlara kaydırma | Tamam |
| 2 | Arama (SQLite FTS5) | Tamam |
| 3 | Sabitlenen mesajlar | Tamam |
| 4 | Konuşma dizileri | Tamam |
| 5 | Sunucuya özel emoji | Tamam |
| 6 | Bot hesapları ve webhook | Tamam |
| 7 | Kısıtlı ağlar: ICE-TCP ve TURN (magnupd içinde) | Tamam |
| 8 | Sesli odada kamera ve ekran paylaşımı | Tamam |
| 9 | Birebir arama | Tamam |
| 10 | Belgeler, site yol haritası, paketler | Tamam (0.9.0) |

## Sonuç (18.12.2026)
- **Veritabanı:** sürüm 4 (2: arama dizini, 3: dizi/sabitleme/emoji, 4: bot ve webhook). Eski veritabanları açılışta kendiliğinden yükseltilir; deneme sunucusunun 0.8 verisi sorunsuz geçti.
- **Protokol:** `magnup/1` içinde yeni metotlar ve olaylar eklendi: `msg.search`, `msg.pin/unpin/pins`, `emoji.list`, `msg.send/history thread`, `voice.media`, `call.*`, `thread.updated`, `message.pinned`, `emoji.updated`, `call.ringing/state`. Eski istemciler bozulmaz. Ayrıntı `protokol/PROTOCOL.md` belgesinde.
- **Yönetim paneli:** yeni "Emoji" ve "Botlar" sayfaları.
- **Portlar:** 50000 artık UDP ve TCP, TURN için 3478 UDP ve TCP. Kurulum betiği dördünü de açar.
- **Denetim:**
  - 104 Rust testi geçti (yeni: arama yetkileri, diziler/sabitleme/emoji, bot/webhook, birebir arama, TURN birim testleri). `clippy` ve `flutter analyze` temiz.
  - Gerçek Chrome tarayıcılarıyla (sahte kamera) denendi: 3 kişilik odada görüntü; yalnızca TCP; yalnızca TURN (UDP ve TCP).
  - Uygulamada Xvfb altında denendi: arama paneli, dizi paneli, sabitlenenler, emoji, BOT etiketi, görüntü sahnesi, ekran paylaşımı, gelen arama kartı, görüşme ve arama kaydı.
- **Bilinen sınırlar:**
  - Bu ortamda kamera yok; uygulamanın kendi kamerası gerçek bir cihazda denenmedi (ekran paylaşımı ve gelen görüntü denendi).
  - Ubuntu'nun varsayılan Wayland oturumunda ekran paylaşımı, kullanılan WebRTC kütüphanesinin PipeWire desteğine bağlı. Seçici boş gelirse X11 oturumu önerilir; sunucuda denendikten sonra netleşecek.
  - Sunucu bir NAT arkasındaysa (ev sunucusu) TURN rölesi, sunucunun kendi genel adresine ulaşamayabilir; bulut sunucularında sorun yok.
  - Büyük odalarda (10+ kamera) simulcast olmadığı için bant genişliği yüksek olur.

## Tasarım notları (ilk taslak, iş sırasında güncellenir)

### 1. Kaydırma
- `msg.history before` zaten var.
- İstemci listenin başına gelince 50 mesaj daha ister.
- Kaydırma konumu korunur; en başa gelince "konuşmanın başı" yazar.

### 2. Arama
- Sunucuda FTS5 tablosu; Türkçe için `unicode61 remove_diacritics 2` ayarı kullanılır (ı/i, ş/s eşleşir).
- Yeni metot `msg.search {query, target?, from?, before?, limit?}`.
- Yalnızca üye olunan kanallar ve kendi özel mesajlar aranır.
- İstemcide Ctrl+F ile arama paneli; sonuca tıklayınca mesaja gidilir.

### 3. Sabitlenen mesajlar
- Yeni metotlar: `msg.pin` / `msg.unpin` (op ve üstü; özel mesajda iki taraf da) ve `channel.pins`.
- Yeni olay: `message.pinned`.
- Kanal başlığında 📌 düğmesi ve liste görünümü.

### 4. Konuşma dizileri
- Mesaja `thread` alanı eklenir (kök mesajın kimliği).
- Kök mesajda yanıt sayısı ve son yanıt zamanı tutulur.
- `msg.send {thread}` ile dizi içinde yazılır; `msg.history {thread}` dizinin geçmişini getirir.
- İstemcide sağda dizi paneli açılır.

### 5. Özel emoji
- Yönetim panelinden PNG, GIF veya WebP yüklenir (en fazla 256 KB, 128 px'e küçültülür).
- Yeni metot `emoji.list`; yeni olay `emoji.updated`.
- Mesajda `:ad:` yazımı görsele dönüşür. Tepkilerde de kullanılır.

### 6. Bot ve webhook
- **Bot:** hesap türü `bot`. Yönetim panelinden oluşturulur, kalıcı anahtar verilir. Aynı protokolle bağlanır; adının yanında BOT etiketi görünür.
- **Webhook:** kanala bağlı, gizli adresli. `POST /api/hooks/{id}/{anahtar}` ile `{text, username?, avatar_url?}` gönderilir.
- Hız sınırı uygulanır.

### 7. TURN
- Kaynak: `magnupd` içinde, RFC 5766 ile uyumlu, UDP ve TCP 3478.
- Kimlik: kısa ömürlü, sunucudaki gizli anahtarla imzalanır. `turn_secret` zaten var; `voice.join` bu kimliği `ice_servers` içinde döndürür.
- Aktarım: yalnızca sunucunun kendi SFU'suna. Açık röle olarak kötüye kullanılmasını önler.
- Güvenlik duvarı: kurulum betiği 3478/udp ve 3478/tcp'yi açar.

### 8. Kamera ve ekran paylaşımı
- SFU (str0m) VP8 görüntü izlerini de iletir.
- Ekran paylaşımı ayrı bir iz olarak etiketlenir.
- İstemci: ızgara görünümü; ekran paylaşımı varsa büyük alan + küçük kişiler.
- Kamera ve ekran seçimi açılır menüyle yapılır.

### 9. Birebir arama
- Altyapı: iki kişilik özel sesli oda.
- Yeni metotlar: `call.start`, `call.accept`, `call.decline`, `call.end`.
- Yeni olaylar: `call.ringing`, `call.state`.
- Çalma: zil sesi ve bildirim; 30 saniyede cevap yoksa "cevapsız arama" olarak özel mesaja düşer.

## Denetim
Her iş bitince şunlar çalıştırılır:
- `cargo test`, `clippy`, `flutter analyze`.
- Ses ve görüntü için aiortc ile sahte katılımcı testi.
- Arayüz için Xvfb altında ekran görüntüleri.
