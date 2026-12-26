# Mağazanızın siparişlerini Destek'e bağlama

Müşteri yazdığında temsilcinin son siparişleri, durumunu ve kargo takibini konuşmanın yanında görmesi
içindir. Mağazanın kendi koduna dokunabilen kişi için yazıldı.

**Magnup'ta değişiklik gerekmez.** Aşağıdaki yol 5.0'daki API ve webhook'larla bugün çalışır; örnek kod
gerçek sunucuya karşı denenir (`tools/e2e/order_sample.py`). İleride eklenebilecek hazır "Siparişler"
kartı §8'de taslak olarak durur; kodlanmadı.

Uçların tamamı: [DESTEK-API.md](DESTEK-API.md).

## 1. Akış

```
Müşteri yazar
   → Magnup mağazanıza haber verir            (webhook: conversation.created)
   → Mağazanız müşteriyi bulur, siparişlerini okur
   → Müşteri kartındaki alanları doldurur     (PATCH /contacts/{id})
   → Son siparişleri iç not olarak yazar      (POST /conversations/{id}/messages, kind: note)

Sipariş durumu değişir
   → Mağazanız kartı günceller                (PATCH /contacts/{id})
```

Webhook ile API birlikte kullanılır: webhook "biri yazdı" der, bilgiyi API ile siz yazarsınız. Magnup
mağazanızın veritabanına ya da yönetim paneline hiç bağlanmaz.

## 2. Uygulamada hazırlık

Hepsi **Destek → Yönetim** altında, yönetici olarak:

1. **Özel alanlar → Alan ekle**, hepsi *müşteri* için:

   | Alanın adı | Tür | Kendiliğinden oluşan anahtar |
   | --- | --- | --- |
   | Son sipariş | Yazı | `son_siparis` |
   | Sipariş durumu | Yazı | `siparis_durumu` |
   | Kargo takip | Yazı | `kargo_takip` |

   Anahtar addan üretilir ve ad sonradan değişse de aynı kalır. Kartta yalnız burada tanımlanan alanlar
   görünür. Bir değer en çok 500 karakterdir.
2. **API ve webhook'lar → Anahtar oluştur:** "okur ve yazar". `mgk_…` ile başlar, bir kez gösterilir.
3. **API ve webhook'lar → Webhook ekle:** adres `https://magazaniz.com/magnup`, olay
   `conversation.created`. İmza anahtarı `whsec_…` ile başlar, bir kez gösterilir.
4. Sitede balon varsa: **Kanallar → site balonu → ⋮ → İmzalı müşteri kimliği → Anahtar oluştur**.

Üç anahtar da yalnız mağazanın sunucusunda, ortam değişkeninde durur. Koda, sayfaya, sohbete yazılmaz.

## 3. Müşteriyi doğru bulma

Yanlış kişinin siparişini göstermek, hiç göstermemekten kötüdür. Kural:

| Kanal | Nasıl eşleşir | Güven |
| --- | --- | --- |
| Site balonu, oturum açmış (imzalı kimlik) | `contact.external_id` = `u:` + üyelik numarasının SHA-256'sı, `contact.verified` = `true` | **Kesin** |
| WhatsApp | `contact.phone`, mağazadaki **doğrulanmış** telefonla | Yüksek: numarayı WhatsApp doğrular |
| E-posta | `contact.email` | Düşük: gönderen adresi taklit edilebilir |
| Site balonu, oturumsuz | Ziyaretçinin yazdığı ad ve e-posta | **Güvenilmez** |

- Kesin ve yüksek olanlarda siparişi yazın. E-postada yazacaksanız notun başına "e-posta adresine göre,
  doğrulanmadı" ekleyin. Oturumsuz ziyaretçide hiçbir şey yazmayın; temsilci sipariş numarasını sorar.
- Bir telefon birden çok üyede kayıtlıysa eşleşmemiş sayın.
- Telefonu karşılaştırırken yalnız rakamlara bakın (`+90 555…`, `90555…`), başındaki sıfırı ülke koduna
  çevirin.

İmzalı kimliğin sayfaya nasıl konduğu: [DESTEK-API.md §3](DESTEK-API.md#3-sitenizdeki-müşteriyi-tanıtma-imzalı-kimlik).
`id` olarak üyelik numarasını verin; e-posta değişebilir, numara değişmez.

## 4. Çalışan örnek (Node.js, ek paket gerekmez)

Dört değişkenle çalışır: `MAGNUP_URL` (ör. `https://chat.magazaniz.com`), `MAGNUP_KEY` (`mgk_…`),
`MAGNUP_HOOK_SECRET` (`whsec_…`), `PORT`. Mağazaya özel olan yalnız `magaza` nesnesindeki iki işlevdir.

```js
// siparis.js
const crypto = require('node:crypto');
const http = require('node:http');
const { MAGNUP_URL, MAGNUP_KEY, MAGNUP_HOOK_SECRET, PORT = '8090' } = process.env;

// ---- Mağazanıza göre değiştirin: kendi veritabanınızdan okuyun ----
const uyeler = [{ no: '7', telefon: '+90 555 111 22 33' }];
const siparisler = [{ no: '1042', uye: '7', durum: 'Kargoda', tutar: '349,90 TL', takip: 'https://kargo.example.com/1042' }];
const magaza = {
  // Kesin eşleşme yoksa null dönün.
  uyeBul({ kimlik, telefon }) {
    if (kimlik) return uyeler.find((u) => 'u:' + crypto.createHash('sha256').update(u.no).digest('hex') === kimlik) || null;
    const ayni = telefon ? uyeler.filter((u) => rakam(u.telefon) === rakam(telefon)) : [];
    return ayni.length === 1 ? ayni[0] : null;
  },
  // En yeni önce.
  sonSiparisler: (uye) => siparisler.filter((s) => s.uye === uye.no).slice(0, 5),
};
// -------------------------------------------------------------------

const rakam = (t) => { const r = String(t).replace(/\D/g, ''); return r.startsWith('0') ? '9' + r : r; };

async function magnup(yontem, yol, govde, ek = {}) {
  const c = await fetch(`${MAGNUP_URL}/api/support/v1${yol}`, {
    method: yontem,
    headers: { authorization: `Bearer ${MAGNUP_KEY}`, 'content-type': 'application/json', ...ek },
    body: govde && JSON.stringify(govde),
    signal: AbortSignal.timeout(10000),
  });
  if (!c.ok) throw new Error(`${yontem} ${yol}: ${c.status}`); // anahtarı ya da gövdeyi günlüğe yazmayın
  return c.json();
}

// Kartı günceller. Sipariş durumu değişince de bunu çağırın (musteri: Magnup'taki müşteri numarası).
async function kartiGuncelle(musteri, son) {
  // attrs bütün olarak değişir: önce okunur ki temsilcinin doldurduğu alanlar silinmesin.
  const { contact } = await magnup('GET', `/contacts/${musteri}`);
  await magnup('PATCH', `/contacts/${musteri}`, {
    attrs: { ...contact.attrs, son_siparis: `#${son.no} · ${son.tutar}`, siparis_durumu: son.durum, kargo_takip: son.takip || '' },
  });
}

async function konusmaAcildi({ conversation: k }) {
  const m = k.contact;
  const uye = magaza.uyeBul({ kimlik: m.verified ? m.external_id : null, telefon: m.verified ? null : m.phone });
  if (!uye) return;
  const liste = magaza.sonSiparisler(uye);
  // Magnup'taki müşteri numarasını saklayın: uye.no ↔ m.id. Durum değişince kartiGuncelle(m.id, …) için gerekir.
  if (!liste.length) return;
  await kartiGuncelle(m.id, liste[0]);
  await magnup('POST', `/conversations/${k.id}/messages`, {
    kind: 'note',
    text: 'Son siparişler:\n' + liste.map((s) => `#${s.no} · ${s.durum} · ${s.tutar}${s.takip ? `\n${s.takip}` : ''}`).join('\n'),
  }, { 'idempotency-key': `siparis-${k.id}` }); // aynı olay iki kez gelirse not ikinci kez yazılmaz
}

function imzaGecerli(baslik, govde) {
  const p = Object.fromEntries(String(baslik || '').split(',').map((x) => x.split('=')));
  if (!/^[0-9a-f]{64}$/.test(p.v1 || '') || !(Math.abs(Date.now() / 1000 - Number(p.t)) <= 300)) return false;
  const b = crypto.createHmac('sha256', MAGNUP_HOOK_SECRET).update(p.t + '.').update(govde).digest();
  return crypto.timingSafeEqual(b, Buffer.from(p.v1, 'hex'));
}

http.createServer((istek, yanit) => {
  const son = (kod) => { yanit.writeHead(kod); yanit.end(); };
  if (istek.method !== 'POST' || istek.url !== '/magnup') return son(404);
  const parca = []; let boy = 0;
  istek.on('data', (d) => { boy += d.length; if (boy > 1e6) istek.destroy(); else parca.push(d); });
  istek.on('end', () => {
    const govde = Buffer.concat(parca); // imza ham gövdeye göredir
    if (!imzaGecerli(istek.headers['x-magnup-signature'], govde)) return son(401);
    son(204); // önce yanıt, sonra iş: 10 saniye içinde dönülmezse olay yeniden gelir
    const olay = JSON.parse(govde);
    if (olay.event === 'conversation.created') konusmaAcildi(olay.data).catch((e) => console.error(e.message));
  });
}).listen(Number(PORT), '127.0.0.1');
```

Önünde Caddy ya da nginx ile `https://magazaniz.com/magnup` adresinden açılır. PHP kullanıyorsanız akış
aynıdır; imza `hash_hmac("sha256", $t . "." . $govde, $gizli)` ve `hash_equals` ile, ham gövde
`file_get_contents("php://input")` ile alınır.

Örnek, yanıtı döndükten sonra çalışır. O sırada mağaza kapanırsa o konuşmanın notu yazılmaz; önemliyse
olayı önce kendi kuyruğunuza yazın.

## 5. Sipariş durumu değişince

Mağazada durum değiştiği yerde, üyenin Magnup'taki müşteri numarası biliniyorsa `kartiGuncelle` çağrılır.
Üye hiç yazmadıysa yapılacak bir şey yoktur. Açık bir konuşma varsa ona da not yazılabilir:
`GET /conversations?q=<e-posta>&status=open`, sonra `kind: "note"`.

Müşteriye kendiliğinden mesaj göndermeyin: WhatsApp 24 saatten sonra yalnız onaylı şablona izin verir, izinsiz
bilgilendirme de ayrı bir hukuk konusudur.

## 6. Güvenlik ve gizlilik

- **Yalnız gerekeni gönderin:** sipariş numarası, durum, tutar, takip bağlantısı. Kart numarası, tam adres,
  kimlik numarası göndermeyin.
- İmzası tutmayan isteği işlemeyin (401). İmzayı ham gövdeden hesaplayın.
- Anahtarı yalnız bu iş için oluşturun, bitiş tarihi verin, sızarsa Yönetim'den silin.
- İptal ve iade gibi işlemleri buradan yaptırmayın; ilk sürüm yalnız gösterir.
- İç notlar ve müşteri alanları müşteriye gönderilmez; not webhook'lara ve API'ye de çıkmaz.
- Destek'te müşteri silinince alanları ve notları da silinir. Mağazada üye silinirse Destek'teki kaydı da
  silinmelidir; bunu uygulamadan yapın (API'de silme yoktur).

## 7. Deneme sırası

1. Yönetim → webhook → **Deneme gönder**: örnek 204 dönmeli (`ping` olayı, bir şey yazmaz).
2. Oturum açmış bir üyeyle balondan yazın: kartta "Doğrulanmış", alanlar dolu, konuşmada not olmalı.
3. Oturumsuz yazın: hiçbir şey yazılmamalı.
4. Başka bir üyeyle yazın: yalnız kendi siparişi görünmeli.
5. Örneği kapatıp yazın, 1 dakika içinde açın: not gelmeli (olay yeniden denenir).

## 8. Taslak: hazır "Siparişler" kartı (kodlanmadı)

Yukarıdaki yolun eksikleri: takip bağlantısı tıklanmaz, kopyalanır; kartta tek sipariş durur; not, yazıldığı
andaki bilgidir. Bunlar yetmezse Magnup'a şu eklenir. Biçim öneridir, başlamadan önce onaylanır.

- Yönetim'de "Sipariş kaynağı": bir `https` adresi ve imza anahtarı.
- Temsilci konuşmayı açınca Magnup sunucusu sorar (müşteri için değil, yalnız temsilci için):

```
POST https://magazaniz.com/magnup/siparisler
X-Magnup-Signature: t=…,v1=…
{"contact": {"external_id": "u:…", "verified": true, "phone": "+90…", "email": "…"}, "limit": 10}

200 {"orders": [{"id": "1042", "status": "Kargoda", "total": "349,90 TL", "created": 1767000000000,
                 "url": "https://magazaniz.com/yonetim/siparis/1042", "tracking": "https://…",
                 "items": [{"name": "Mavi kazak, L", "quantity": 1}]}]}
```

- Yanıt saklanmaz, en çok bir dakika bellekte tutulur; 5 saniyede gelmezse kart "şu an alınamadı" der.
- Webhook'lardaki adres kuralları geçerlidir: yalnız genel `https`, yönlendirme izlenmez.

§3'teki eşleştirme kuralları orada da aynıdır; §4 için yazılan `uyeBul` ve `sonSiparisler` olduğu gibi
kullanılır, yani bugün yapılan iş boşa gitmez.
