# magnupd ↔ magnup-omni iç protokolü

Karar: [0062](kararlar/0062-omnichannel-5-0.md) · Plan: [OMNICHANNEL.md §3](OMNICHANNEL.md#3-mimari) ·
Kod: `crates/magnupd/src/omni.rs` · Sürüm: 5.0

`magnup-omni`, destek merkezinin dış kanallarını (Telegram, e-posta; sonra WhatsApp, Instagram,
Messenger) çalıştıran ayrı servistir. Konuşmaların tek sahibi magnupd'dir; magnup-omni veri
tutmaz, magnupd'den kanalları alır, gelen mesajı verir, giden yanıtı alıp gönderir.

## Güvenlik

- **Ayrı dinleyici:** `[support] omni_listen` (ör. `127.0.0.1:8092`). Genel dinleyicide ve Caddy
  arkasında bu yollar **yoktur**.
- **Yalnız yerel:** adres loopback olmalıdır. Başka makinede çalışan bir magnup-omni için
  `omni_remote = true` gerekir; o zaman bu portu yalnız o makineye açan bir güvenlik duvarı şarttır.
- **Jeton:** her istekte `Authorization: Bearer <omni_token>`. En az 32 karakter; daha kısaysa ya da
  yoksa dinleyici açılmaz ve her istek `503` alır. Karşılaştırma sabit sürededir.
- **Sırlar:** `/omni/v1/inboxes` kanalların sırlarını (bot jetonu, posta parolaları) açık olarak
  verir; bu yüzden jeton sunucu sahibinin kontrolündeki yapılandırma dosyasında durur.
- **Gövde sınırı:** 256 KB (dosyalarda 25 MB).

Jeton üretmek için: `openssl rand -base64 33`

```toml
[support]
enabled = true
omni_listen = "127.0.0.1:8092"
omni_token = "…en az 32 karakter…"
```

## Kurulum (resmi paketle)

`magnup-omni` sunucu paketiyle kurulur ve `magnup-omni` adlı ayrı, yetkisiz bir kullanıcıyla
çalışır. `/etc/magnup-omni/token` dosyası olmadan **başlamaz**. Açmak için sunucuda:

```sh
T="$(openssl rand -base64 33)"
# 1) magnupd'ye: /etc/magnupd/magnupd.toml içine
#    [support]
#    enabled = true
#    omni_listen = "127.0.0.1:8092"
#    omni_token = "<T'nin değeri>"
# 2) magnup-omni'ye (yalnız root yazar, yalnız magnup-omni okur):
printf '%s\n' "$T" | sudo install -m 640 -o root -g magnup-omni /dev/stdin /etc/magnup-omni/token
sudo systemctl restart magnupd magnup-omni
journalctl -u magnup-omni -n 20
```

Sonra uygulamada Destek → ⚙ (Çalışma alanını yönet) → Kanallar → **Telegram botu ekle**.
Telegram'da @BotFather → `/newbot` ile bot açılır, verdiği jeton yapıştırılır. Bot birkaç saniye
içinde "Bağlı: @bot_adı" olur; müşteriler bota yazınca konuşma Destek'e düşer.

Telegram bağlantısı uzun yoklama (`getUpdates`) ile yapılır: sunucunun dışarıdan erişilebilir bir
adresi gerekmez. Aynı bot başka bir serviste webhook ile kullanılıyorsa Telegram buna izin vermez;
durum "Conflict" olarak görünür.

## Yöntemler

Hepsi JSON. Hata: `400 {"error": "<alan>"}`, `401`, `404`, `503`.

### `GET /omni/v1/inboxes`

Açık ve sırları olan, magnup-omni'nin çalıştırdığı türdeki (`telegram`, `email`) kutular:

```json
{"inboxes": [{"id": 3, "ws": 1, "kind": "telegram", "config": {}, "secrets": {"token": "123:ABC…"}}]}
```

Sırları açılmayan kutu (ör. `support.key` değişmiş) listeye girmez, günlüğe uyarı yazılır.
magnup-omni bunu düzenli aralıklarla (ör. 30 sn) okur; kapanan kutuyu durdurur, yeni kutuyu başlatır.

### `POST /omni/v1/status`

`{"inbox": 3, "ok": false, "error": "Unauthorized", "info": {"bot_username": "dukkan_bot"}}`

Kanalın durumu; alanın yöneticileri kutu listesinde görür. `info` içinden yalnız `bot_username`
ve `address` saklanır. Üyelere yalnız durum gerçekten değişince olay gider (her yoklamada değil).

### `POST /omni/v1/inbound`

```json
{"inbox": 3, "sender": "555001", "name": "Ali", "email": "", "phone": "",
 "external_id": "555001:17", "subject": "", "text": "Merhaba", "files": ["…"]}
```

→ `{"result": "new", "conversation": 9, "message": 41}` · `{"result": "duplicate"}` ·
`{"result": "dropped"}` (kutu kapalı ya da müşteri engelli).

- `sender`: müşterinin o kanaldaki kimliği (Telegram sohbet kimliği, e-posta adresi). Müşteri bununla
  bulunur ya da açılır.
- `external_id`: mesajın kanaldaki kimliği; aynısı ikinci kez gelirse yazılmaz.
- `files`: önce `POST /omni/v1/files` ile yüklenen dosyaların kimlikleri (en çok 10).
- Metin dışarıdan gelir: reddedilmez, temizlenir (kontrol karakterleri boşluk olur, 20 000
  karakterde kesilir).

### `POST /omni/v1/outbox`

`{"limit": 20}` (1–100) → sıradaki yanıtları **sahiplenir** (`sending`) ve verir:

```json
{"items": [{"id": 42, "inbox": 3, "kind": "telegram", "conversation": 9, "text": "…",
            "subject": "", "to": {"name": "Ali", "email": "", "external_id": "555001"},
            "reply_to": "555001:17", "agent": "Mavis", "created": 1766…}]}
```

- Yalnız `out` (yanıt). **İç notlar burada hiçbir zaman yoktur.**
- Bir yanıt bir kez verilir. 5 dakika içinde teslim durumu bildirilmezse (magnup-omni gönderirken
  durduysa) yeniden sıraya girer; bu yüzden gönderim "en az bir kez"dir.
- `reply_to`: konuşmada müşteriden gelen son mesajın kanal kimliği (e-postada `In-Reply-To`).

### Dosyalar

- `POST /omni/v1/files/{kutu}`: gövde dosyanın kendisi, `X-Filename` adı (yüzde kodlu) → `{"file": id}` ya da
  `{"refused": "kind" | "size"}` (mesaj yine gelir, dosyanın yalnız adıyla).
  Meta'dan sonradan indirilen dosya için `X-Media: <iş>`: dosya doğrudan bekleyen mesaja bağlanır.
- `GET /omni/v1/files/{id}`: giden yanıtın dosyası. Kuyruk öğelerinde `files: [{id, name, mime, size, url}]`
  gelir; `url` imzalı ve tam adrestir (Instagram dosyayı adresten alır).
- `POST /omni/v1/media` `{limit?}` → `{items: [{id, inbox, ref}]}`: Meta'nın webhook'ta yalnız adını verdiği
  dosyalar. İki dakikalığına alınır, beş denemeden sonra bırakılır. İndirme yalnız Meta'nın alan adlarından
  yapılır. `POST /omni/v1/media/{id}`: indirilemez (silinmiş, çok büyük, program), vazgeçildi.
- Yanıtın bir parçası gidip kalanı gidemezse yanıt "başarısız" olur ve kendiliğinden yinelenmez (müşteri aynı
  şeyi iki kez almasın).

### `POST /omni/v1/templates`

`{"inbox": 3, "templates": [{"name": "siparis_durumu", "language": "tr", "body": "Merhaba {{1}}…"}]}`

Bir WhatsApp kutusunun Meta'da **onaylı** şablonları (magnup-omni `waba_id` varsa yarım saatte bir
okur). Ad yalnız küçük harf, rakam ve `_`; dil ≤ 15; gövde ≤ 1024; en çok 200 şablon. Liste
öncekinin yerine geçer. Kuyruktaki şablonlu yanıtta `template: {name, language, params}` gelir;
magnup-omni onu Meta'nın şablon biçiminde gönderir.

### `POST /omni/v1/delivery`

`{"message": 42, "status": "sent", "external_id": "555001:18"}` ·
`{"message": 42, "status": "failed", "error": "Forbidden: bot was blocked by the user"}`

- Durum yalnız ileri gider: `queued` → `sending` → `sent` → `delivered` → `read`.
- `failed` okunmadan önce olabilir; nedeni (300 karakter) temsilciye gösterilir.
- → `{"changed": true | false}`; değişince üyelere `support.msg.updated`.

## Köprüler (K7, docs/KOPRULER.md)

Aynı dinleyici ve jeton; hepsi `POST`. `[bridges] networks` boşsa hepsi 404 döner. Destek kapalı
olsa da köprüler açıksa dinleyici açılır.

| Yol | Gövde → yanıt |
| --- | --- |
| `/omni/v1/bridges` | `{}` → `{accounts: [{id, network, config, session}], bots: [{id, network, secrets, links: [{id, external}]}], telegram, history_days}` |
| `…/work` | `{}` → `{work, changed}`; iş: `login`, `answer`, `retry`, `logout`, `read` (bellekten, bir kez), `send`, `link` (sahiplenilir, 5 dk'da bildirilmezse yeniden verilir) |
| `…/account` | `{account, state?, step?, name?, error?, session?}` |
| `…/rooms` | `{account, rooms: [{id, name, kind, locked?}]}` |
| `…/messages` | `{account, messages: [{room, room_name?, kind?, id, author?, mine?, text, at?, op?: new/edit/delete, old?}]}`; `old`: geçmiş, bildirimsiz ve okunmuş; silmede `room` boş olabilir |
| `…/done` | `{message \| out, status, external_id?, error?}` |
| `…/bot` | `{bot, state, name?, error?, url?, channels?}` |
| `…/link` | `{link, id, op?, author, text}`: eşlenen kanalda karşıda söylenen |

Kaldırılmış hesap, bot ya da eşleme için yanıt 404'tür; magnup-omni yeniden denemez. WhatsApp için
magnup-omni her hesaba bir `magnup-wa-bridge` süreci açar ve satır satır JSON ile konuşur.
