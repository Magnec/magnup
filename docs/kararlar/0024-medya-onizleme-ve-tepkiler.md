# 0024: Bağlantı önizlemeleri, medya ve tepkiler

**Durum:** Kabul edildi
**Tarih:** 2026-12-18

## Karar
- **Resimler** (jpg, png, gif, webp bağlantıları) mesajın altında önizleme olarak gösterilir.
- **Video dosyaları** (mp4, webm) uygulama içinde oynatılır. Bunun için `media_kit` (mpv tabanlı) kullanılır; Ubuntu paketi `libmpv` bağımlılığı kazanır.
- **YouTube:** Kart olarak gösterilir (küçük resim, başlık, kanal adı); tıklanınca tarayıcıda açılır. Uygulama içinde oynatma, mpv ve yt-dlp gerektirdiği ve YouTube değişikliklerinde bozulabildiği için seçilmedi.
- **Gizlilik:** Önizlemeler bağlantının sunucusuna sizin adresinizden istek gönderir. Ayarlarda "Bağlantı önizlemelerini otomatik yükle" anahtarı olur (varsayılan açık); kapatılınca önizleme tıklanınca yüklenir.
- **Emoji tepkileri:** IRCv3 `TAGMSG` ve `+draft/react` etiketiyle gönderilir; mesaj kimliği (`msgid`) gerekir. Sunucu `message-tags` desteklemiyorsa tepki düğmesi gizlenir.
- **Yanıtla:** IRCv3 `+draft/reply` etiketi. Sunucu desteklemiyorsa klasik IRC biçimi kullanılır: mesajın başına `nick:` eklenir.
- **Yazıyor göstergesi:** IRCv3 `+typing` etiketi; destekleyen sunucularda.
- **Sesli bildirim** için kendi ürettiğimiz kısa bir ses dosyası kullanılır (telifli ses yok).
