# Destek API'si ve webhook'lar

Destek merkezindeki bir çalışma alanını kendi sistemlerinize (CRM, sipariş takibi, kendi uygulamanız)
bağlamak içindir. English: [DESTEK-API.en.md](DESTEK-API.en.md)

- **API:** sisteminiz sunucuyu çağırır; konuşmaları okur, yanıtlar, atar, etiketler.
- **Webhook:** Destek'te bir şey olunca sunucu sizin adresinizi çağırır.

Mağaza siparişlerini göstermek için hazır yol ve örnek kod: [SIPARIS-ENTEGRASYONU.md](SIPARIS-ENTEGRASYONU.md).

İkisi de uygulamada **Destek → Yönetim → API ve webhook'lar** sayfasından açılır (yönetici gerekir).

## 1. API

Adres: `https://sunucunuz/api/support/v1`. Her istekte anahtar gönderilir:

```bash
curl https://chat.example.com/api/support/v1/me -H "Authorization: Bearer mgk_…"
```

### 1.1 Anahtarlar

- Anahtar oluşturulurken bir kez gösterilir. Sunucu yalnız özetini (SHA-256) saklar.
- **Yalnız okur** ya da **okur ve yazar**. İsterseniz bitiş tarihi olur.
- Anahtar tek bir çalışma alanına aittir ve onu oluşturan kişinin **o anki** rolüyle çalışır. Kişi
  alandan çıkarılırsa ya da hesabı askıya alınırsa anahtar da durur.
- Üyelik, kanal ayarı, webhook ve anahtar yönetimi API'den yapılamaz.
- Anahtarı tarayıcıda çalışan koda ya da mobil uygulamaya koymayın: yalnız kendi sunucunuzda durmalı.

### 1.2 Uçlar

| Yöntem ve yol | Ne yapar |
| --- | --- |
| `GET /me` | Anahtarın alanı, yetkisi, kişisi |
| `GET /inboxes` · `/members` · `/teams` | Kanallar, üyeler, ekipler |
| `GET /conversations?status=&assignee=&team=&inbox=&label=&priority=&q=&before=` | Konuşmalar, en son hareketli önce, sayfada 50. `status`: `open` (varsayılan), `pending`, `snoozed`, `resolved`, `all`. `assignee`: `none` ya da kullanıcı adı. `q`: mesajlarda geçen kelimeler, müşterinin adı, e-postası, telefonu ya da `#numara` |
| `GET /conversations/{id}` | Bir konuşma |
| `GET /conversations/{id}/messages?before=` | Mesajlar, eskiden yeniye, sayfada 50 |
| `POST /conversations/{id}/messages` | Yanıt: `{"text": "…", "files"?: ["dosya id"]}`. İç not: `{"kind": "note", "text": "…"}`. WhatsApp şablonu: `{"kind": "template", "template": {"name", "language", "params": []}}` |
| `POST /conversations/{id}/assign` | `{"user": "ad" \| null, "team": id \| null}` |
| `POST /conversations/{id}/status` | `{"status": "open" \| "pending" \| "snoozed" \| "resolved", "snooze_until"?: ms}` |
| `POST /conversations/{id}/priority` | `{"priority": "none" \| "low" \| "medium" \| "high" \| "urgent"}` |
| `POST /conversations/{id}/labels` | `{"add": ["kargo"], "remove": []}` |
| `GET /contacts?q=&before=` · `POST /contacts` | Müşteri arama, ekleme: `{"name", "email", "phone", "lang", "attrs"}` |
| `GET /contacts/{id}` · `PATCH /contacts/{id}` | Bir müşteri; değiştirme |
| `POST /inboxes/{id}/messages` | Kendi kanalınızdan müşteri mesajı (§1.4) |
| `POST /files` | Dosya yükler: gövde dosyanın kendisi, `X-Filename` adı (yüzde kodlu), en çok 25 MB → `{"file": {"id", …}}`. Kimliği bir mesajın `files` alanına yazılır |
| `POST /messages/{id}/delivery` | Kendi kanalınızda yanıtın durumu (§1.4) |

Zamanlar 1970'ten beri milisaniyedir. Sonraki sayfa: listelerde `more` doğruysa son öğenin `updated,id`
değerleriyle `before=1767000000000,42`; mesajlarda yanıttaki `before` ile `before=123`.

Mesajlardaki `files` öğelerinin `url`'si iki gün geçerli, imzalı bir adrestir: dosyayı o sürede indirin,
adresi saklamayın. İç notlar API'den **okunmaz**. API ile yazılan mesajda uygulama "API: anahtar adı" gösterir.

### 1.3 Hatalar, sınırlar, tekrar

- Hata: `{"error": {"code": "not_found", "message": "…"}}`. Kodlar: 400 `bad_request`, 401 `unauthorized`,
  403 `forbidden`, 404 `not_found`, 409 `conflict`, 413 `too_large`, 429 `rate_limited`.
- Anahtar başına saniyede 10 istek (kısa süreli 60). 429'da `Retry-After` kadar bekleyin. İstek en çok 64 KB.
- Yanıt gönderirken `Idempotency-Key: siparis-1042-kargo` başlığı verin: bağlantı kopup aynı istek
  yinelenirse mesaj ikinci kez gitmez, ilk mesaj döner.

### 1.4 Kendi kanalınız

Kendi uygulamanızdaki sohbeti Destek'e bağlamak için **Kanallar → Kanal ekle → API** ile bir kanal açın;
satırında kanal numarası yazar.

1. Müşteri yazınca: `POST /inboxes/{kanal}/messages`
   `{"sender": "musteri-7", "name": "Ayşe", "text": "Merhaba", "external_id": "mesaj-123", "files": ["dosya id"]}`.
   `sender` müşterinin sizdeki değişmeyen kimliğidir. Aynı `external_id` ikinci kez gelirse yok sayılır.
2. Temsilci yanıtlayınca `message.created` webhook'u gelir: `message.kind` = `out`; kime gideceği
   `conversation.contact.external_id` alanındadır.
3. İsterseniz sonucu bildirin: `POST /messages/{id}/delivery` `{"status": "delivered"}`
   (`sent`, `delivered`, `read`, `failed` ve `error`).

Gerçek kanalların (WhatsApp, site balonu…) müşterileri adına mesaj yazılamaz.

## 2. Webhook'lar

Adres `https://` olmalı ve internetten erişilebilmeli; iç ağ adreslerine gönderilmez, yönlendirme izlenmez.

### 2.1 Olaylar

| Olay | `data` içinde |
| --- | --- |
| `conversation.created` | `conversation` |
| `message.created` | `conversation`, `message` (gelen ve giden; iç not **gelmez**) |
| `conversation.assigned` | `conversation`, `user`, `team`, `by`, `rule` |
| `conversation.status` | `conversation`, `status`, `by`, `rule` |
| `csat.answered` | `conversation`, `rating`, `comment` |
| `sla.missed` | `conversation`, `kinds` (`first`, `next`, `resolve`) |
| `bot.handoff` | `conversation`, `why`: bot konuşmayı bir kişiye devretti |
| `rule` | `conversation`, `rule`: otomasyon kuralının "Webhook çağır" eylemi (seçili olay gerekmez) |
| `ping` | Uygulamadaki "Deneme gönder" |

```json
{"id": "evt_…", "event": "message.created", "created": 1767000000000,
 "workspace": {"id": 3, "name": "Dükkan"},
 "data": {"conversation": {"id": 42, "contact": {"id": 9, "name": "Ayşe", "external_id": "musteri-7"}},
          "message": {"id": 1204, "kind": "in", "text": "Merhaba"}}}
```

### 2.2 İmzayı doğrulayın

Her istekte `X-Magnup-Signature: t=<saniye>,v1=<hex>` vardır. `v1`, imza anahtarınızla (`whsec_…`)
`"<t>.<gövde>"` metninin HMAC-SHA256'sıdır. **Ham gövdeyi** kullanın ve beş dakikadan eski `t`'yi reddedin.

```python
import hashlib, hmac, time

def gecerli(gizli: str, baslik: str, govde: bytes) -> bool:
    p = dict(x.split("=", 1) for x in baslik.split(","))
    if abs(time.time() - int(p["t"])) > 300:
        return False
    beklenen = hmac.new(gizli.encode(), p["t"].encode() + b"." + govde, hashlib.sha256).hexdigest()
    return hmac.compare_digest(beklenen, p["v1"])
```

```js
const crypto = require('node:crypto');
function gecerli(gizli, baslik, govde) { // govde: ham Buffer
  const p = Object.fromEntries(baslik.split(',').map((x) => x.split('=')));
  if (!/^[0-9a-f]{64}$/.test(p.v1 || '') || Math.abs(Date.now() / 1000 - Number(p.t)) > 300) return false;
  const b = crypto.createHmac('sha256', gizli).update(p.t + '.').update(govde).digest('hex');
  return crypto.timingSafeEqual(Buffer.from(b), Buffer.from(p.v1));
}
```

### 2.3 Teslim

- 10 saniye içinde 2xx dönün; uzun işi sonra yapın.
- Olmazsa 1 dk, 5 dk, 30 dk, 2 sa, 6 sa ve 12 sa sonra yeniden denenir. Aynı olay iki kez gelebilir:
  `id` ile ayıklayın. Yeniden denemeler yüzünden sıra değişebilir: `created`'a bakın.
- 410 dönerseniz webhook kapanır. Üç gün hiç ulaşılamazsa da kapanır ve uygulamada nedeni görünür.
- Son gönderimler uygulamada görünür ve yeniden gönderilebilir. İçerikleri en çok 7 gün saklanır;
  müşteri silinince onunkiler de silinir.

Sınırlar: alan başına 10 webhook, 20 anahtar.

## 3. Sitenizdeki müşteriyi tanıtma (imzalı kimlik)

Sitenizde oturum açmış müşterinin kim olduğunu sunucunuz imzalarsa balon onu tanır: adını yeniden
yazmaz, konuşmalarını her cihazda görür, temsilci yanında **Doğrulanmış** yazar. İmzasız ya da yanlış
imzalı kimlik kabul edilmez; kimse başkasının yerine geçemez.

1. **Kanallar → site balonu → ⋮ → İmzalı müşteri kimliği → Anahtar oluştur.** Anahtar bir kez gösterilir.
   Yalnız sunucunuzda durmalı; sayfaya yazmayın.
2. Sayfanızda, balonun kodundan **önce** `window.magnupIdentity` verin:

| Alan | |
| --- | --- |
| `id` | Müşterinin sizdeki değişmeyen numarası (zorunlu, ≤ 200) |
| `email`, `name` | İsteğe bağlı; yoksa boş yazı `""` |
| `exp` | Bitiş, saniye olarak (en çok 30 gün sonrası; bir saat yeter) |
| `hash` | `id\nemail\nname\nexp` metninin anahtarınızla HMAC-SHA256'sı, hex |

```php
<?php
$secret = getenv("MAGNUP_SECRET");
$id = (string) $user->id; $email = $user->email; $name = $user->name;
$exp = time() + 3600;
$hash = hash_hmac("sha256", "$id\n$email\n$name\n$exp", $secret);
?>
<script>window.magnupIdentity = <?= json_encode(compact("id", "email", "name", "exp", "hash"), JSON_HEX_TAG) ?>;</script>
```

```js
// Node.js
const crypto = require('node:crypto');
function kimlik(gizli, { id, email = '', name = '' }) {
  const exp = Math.floor(Date.now() / 1000) + 3600;
  const hash = crypto.createHmac('sha256', gizli).update(`${id}\n${email}\n${name}\n${exp}`).digest('hex');
  return { id, email, name, exp, hash }; // sayfaya JSON.stringify(...).replace(/</g, '\\u003c') ile yazın
}
```

```python
import hashlib, hmac, time

def kimlik(gizli: str, id: str, email: str = "", name: str = "") -> dict:
    exp = int(time.time()) + 3600
    metin = f"{id}\n{email}\n{name}\n{exp}"
    return {"id": id, "email": email, "name": name, "exp": exp,
            "hash": hmac.new(gizli.encode(), metin.encode(), hashlib.sha256).hexdigest()}
```

Kabul edilmezse tarayıcının konsolunda `magnupIdentity was refused` yazar: anahtarı, `exp`'i ve metnin
sırasını denetleyin. Anahtarı yenilerseniz eski imzalar hemen geçersiz olur.
