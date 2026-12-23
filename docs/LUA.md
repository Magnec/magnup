# Lua betikleri

Sürüm: magnupd 3.0 · Karar: [0048 §F](kararlar/0048-surum-2-0-kapsami.md), [0050 §G](kararlar/0050-surum-3-0-kapsami.md) · English: [LUA.en.md](LUA.en.md) · Panel: **Betikler** (`/dashboard#scripts`)

Lua betikleri sunucunun **içinde**, kapalı bir kutuda çalışan küçük programlardır. Bot yazmak
için ayrı bir bilgisayar, anahtar ya da kütüphane gerekmez: kodu panele yazar, **Kaydet** ve
**Aç** dersiniz. Betik mesajlara, yeni üyelere, komutlara, düğmelere ve zamanlayıcılara
tepki verir; mesaj gönderir, tepki ekler, izin verdiğiniz rolleri verir, küçük bir depoda veri
saklar.

1. [Kimler yazabilir](#1-kimler-yazabilir)
2. [Hızlı başlangıç](#2-hızlı-başlangıç)
3. [Olaylar](#3-olaylar)
4. [API](#4-api)
5. [Sınırlar ve kapalı kutu](#5-sınırlar-ve-kapalı-kutu)
6. [Panel: düzenleyici, dene, günlük](#6-panel-düzenleyici-dene-günlük)
7. [Örnekler](#7-örnekler)
8. [Sık sorulanlar](#8-sık-sorulanlar)

---

## 1. Kimler yazabilir

- **Yalnızca sunucu sahibi.** Yöneticiler Betikler sayfasını açabilir ama betikleri göremez ve
  değiştiremez; sunucu bunu her istekte denetler (`403`).
- Her betiğin kendi **bot hesabı** vardır (`betik-ad`); mesajları, tepkileri ve komutları o
  hesaptan gelir ve uygulamada **BOT** etiketiyle görünür.
- Oluşturma, değiştirme, açma, kapatma ve silme **denetim kaydına** yazılır
  (`script.create`, `script.update`, `script.enable`, `script.disable`, `script.delete`;
  art arda hatalarla kendiliğinden kapanma `script.auto_disable`, yapan: Sunucu). Betiğin
  verdiği roller `role.give`/`role.take` olarak, betiğin adıyla yazılır.

## 2. Hızlı başlangıç

Panel → **Betikler → Yeni betik**. Örnek kod hazır gelir:

```lua
-- Bir mesaja cevap
magnup.on("message", function(m)
  if m.text == "!zar" then
    m:reply("🎲 " .. math.random(1, 6))
  end
end)

-- Bir komut: kanalda /merhaba yazılınca çalışır
magnup.command("merhaba", "Selam verir", function(ctx)
  local n = (magnup.store.get("sayaç") or 0) + 1
  magnup.store.set("sayaç", n)
  ctx:reply("Merhaba @" .. ctx.user .. "! Bu komut " .. n .. ". kez çalıştı.")
end)
```

**Kaydet** → sağ üstteki anahtarla **aç**. Komut hemen herkesin `/` menüsünde görünür;
**Komutlar** sayfasından kimlerin ve hangi kanallarda kullanabileceği sınırlanabilir.

**Nasıl çalışır?** Her olayda betik **temiz bir Lua ortamında** baştan yüklenir: en üst düzey
kod çalışır (olaylar, komutlar ve zamanlayıcılar kaydedilir), sonra olayın işleyicisi
çağrılır. Bu yüzden bir global değişken iki olay arasında **saklanmaz**; kalıcı veri için
`magnup.store` kullanın. En üst düzeyde mesaj gönderme gibi eylemler yasaktır.

## 3. Olaylar

| Kayıt | Ne zaman | İşleyiciye gelen |
|---|---|---|
| `magnup.on("message", f)` | Bir kişi bir kanala mesaj yazınca | `m` (aşağıda) |
| `magnup.on("message", f, {bots = true})` | Bir kişi **ya da bir bot** bir kanala yazınca ([3.1](#31-botların-mesajları-ve-döngü-koruması)) | `m` |
| `magnup.on("dm", f)` | Biri **betiğin kendi botuna** özelden yazınca ([3.2](#32-özel-mesajlar)); `{bots = true}` ile botlar da | `m` |
| `magnup.on("join", f)` | Sunucuya yeni bir üye katılınca | `{name, display}` |
| `magnup.command(…)` | Biri betiğin komutunu çalıştırınca | `ctx` |
| `magnup.on("button", f)` | Biri betiğin bir mesajındaki düğmeye ya da seçim menüsüne basınca | `ctx` |
| `magnup.every(dakika, f)` | Her N dakikada bir (1–10080) | — |

**Mesaj `m`:** `m.id`, `m.channel` (`"#genel"`; özel mesajda yazanın kendisi, `"@ali"`),
`m.author` (kullanıcı adı), `m.text`, `m.ts` (ms), `m.thread` (alt başlıktaysa kökün numarası),
`m.bot` (yazan bir bot mu) ve yöntemler: `m:reply(mesaj)` (aynı kanala ya da aynı özel
konuşmaya, bu mesaja yanıt olarak), `m:react("👍")`.

**Komut `ctx`:** `ctx.name`, `ctx.options` (`{seçenek = değer}`), `ctx.user`, `ctx.channel` ve
`ctx:reply(mesaj)` (kanala), `ctx:reply_private(mesaj)` (yalnızca çağıran görür). İlk cevap
etkileşimin cevabıdır, sonrakiler ek cevap olarak gider. İşleyici hiç cevap vermezse kişiye
yalnızca kendisinin gördüğü “✓” düşer (Bot yanıt vermedi görünmez).

**Düğme `ctx`:** `ctx.id` (düğmenin `id`'si), `ctx.values` (seçim menüsü), `ctx.user`,
`ctx.channel`, `ctx.message_id` ve `ctx:reply(…)`, `ctx:reply_private(…)`, `ctx:update(…)`
(düğmenin olduğu mesajı değiştirir).

### 3.1 Botların mesajları ve döngü koruması

Kanaldaki botların (Bot API'siyle yazılan botlar, hazır botlar, başka betikler) mesajlarını
görmek isteyen betik bunu açıkça söyler:

```lua
magnup.on("message", function(m)
  if m.bot and m.author == "haber" then m:react("📰") end
end, {bots = true})
```

`{bots = true}` olmayan işleyiciye bot mesajı gelmez (2.0'daki gibi). Aynı betikte iki
işleyici olabilir: biri yalnız kişiler için, biri herkes için. Botların birbirine sonsuza
kadar cevap vermemesi için:

- Betik **kendi botunun** mesajlarını hiçbir zaman görmez.
- **Zincir sınırı:** bir kişinin mesajına cevap veren betiğin mesajı 1. halkadır; ona cevap
  veren betiğin mesajı 2. halka; 2. halkaya verilen cevap (3. halka) **hiçbir betiğe gitmez**.
  Dışarıdaki bir botun mesajı, aynı konuşmada bir betik son 10 saniyede yazdıysa onun bir
  sonraki halkası sayılır; böylece bir dış botla betik arasındaki “top sektirme” de durur.
- Bir betik bir konuşmada dakikada en çok **20** bot mesajı görür; fazlası atlanır.
- Betik başına dakikada 120 çalışma ve 30 mesaj sınırları ([5](#5-sınırlar-ve-kapalı-kutu))
  bunlara da uygulanır.

### 3.2 Özel mesajlar

```lua
magnup.on("dm", function(m)
  if m.text == "yardım" then m:reply("Komutlarım: /dice, /kur") end
end)
```

- Yalnızca **betiğin kendi botuna** yazılan özel mesajlar gelir. İki kişi arasındaki özel
  mesajlar hiçbir betiğe **asla** gitmez.
- **Uçtan uca şifreli** özel mesajları sunucu okuyamaz; bunlar betiğe hiç gelmez.
- `m:reply(…)` aynı özel konuşmaya yazar. `magnup.send("@kişi", …)` ile de özelden
  yazılabilir (2.0'dan beri).
- Botların özel mesajları yalnızca `magnup.on("dm", f, {bots = true})` ile gelir; zincir
  sınırı burada da geçerlidir.

### 3.3 Komut tanımlama

Üç yazılış:

```lua
magnup.command("ad", "Açıklama", function(ctx) … end)
magnup.command("ad", "Açıklama", {{name = "kişi", type = "user", required = true}}, function(ctx) … end)
magnup.command{name = "ad", description = "Açıklama", options = {…}, permission = "moderator", run = function(ctx) … end}
```

Seçenekler Bot API'sindekiyle aynıdır ([BOT-API.md §7.2](BOT-API.md#72-bot-komutu-kaydetmek)):
`string`, `integer`, `number`, `boolean`, `user`, `channel`, `role` ve betiklere özel
`duration` (`10dk`, `2sa`, `1g`; değer milisaniye). Bir betikte en çok 25 komut, 10
zamanlayıcı.

## 4. API

Bir **mesaj** bir metin ya da Bot API'sindeki biçimde bir tablodur:
`{text = "…", embeds = {{title = "…", description = "…", color = "#FF643D"}}, components = {…}}`.

| İşlev | Ne yapar | Bir çalışmada en çok |
|---|---|---|
| `magnup.send(hedef, mesaj)` | `#kanal`a ya da `@kişi`ye yazar; `{id, channel}` döner. Bot kanalda değilse önce katılır. | 10 (cevaplarla birlikte) |
| `magnup.react(mesaj_no, emoji)` | Tepki ekler | 20 |
| `magnup.role_add(kişi, rol)` / `magnup.role_remove(kişi, rol)` | Rolü (ad ya da numara) verir/alır; yalnızca paneldeki **Verebileceği roller** listesindekiler | 5 |
| `magnup.user(ad)` | `{name, display, bot, owner, roles, joined, online}` ya da `nil` | depo sınırı |
| `magnup.store.get(anahtar)` | Saklanan değer ya da `nil` | 200 (depo işlemleri) |
| `magnup.store.set(anahtar, değer)` | Metin, sayı, mantıksal ya da tablo saklar (`nil` siler) | 〃 |
| `magnup.store.delete(anahtar)`, `magnup.store.keys([önek])` | Siler; anahtarları listeler | 〃 |
| `magnup.http_get(adres)` | `{status, body}`; yalnızca **İzin verilen siteler** | 3 |
| `magnup.json.encode(t)`, `magnup.json.decode(metin)` | JSON çevirisi | — |
| `magnup.time()` | Şimdiki zaman (ms) | — |
| `magnup.log(…)`, `print(…)`, `magnup.warn(…)` | Günlüğe yazar | 50 satır |
| `os.time()`, `os.clock()` | Saniye; çalışmanın başından beri geçen süre | — |

Hata olunca işlev Lua hatası fırlatır (`pcall` ile yakalanabilir); mesaj Türkçedir:
“izin yok”, “betiğin botu bu kanalın üyesi değil”, “dakikada en çok 30 kez (send)”…

**Rol verme sınırları:** yönetim izni olan roller (yönetici, mesaj yönetme, atma, yasaklama,
susturma, rol/kanal/sunucu yönetme…), `@herkes` ve sunucu sahibinin rolleri betikle
değiştirilemez; listeye yalnızca sizin verebileceğiniz roller eklenebilir.

**HTTP:** yalnızca `GET`, yalnızca listedeki alan adları ve alt alan adları, 10 saniye, en
çok 256 KiB, en çok 3 yönlendirme (yönlendirilen adres de listede olmalı). Yerel ağ adresleri (127.0.0.1, 10.x, 192.168.x,
169.254.x, ::1 …) her zaman kapalıdır. İstek beklerken geçen süre çalışma süresine
sayılmaz.

**Depo:** betik başına en çok 1000 anahtar, değer başına 16 KiB (JSON olarak). Betik
silinince deposu da silinir.

## 5. Sınırlar ve kapalı kutu

| Sınır | Değer |
|---|---|
| Kod | en çok 64 KiB; en çok 20 betik |
| Bellek | çalışma başına 8 MiB |
| Süre | çalışma başına 1 saniye (HTTP bekleme hariç) |
| Komut sayısı | çalışma başına 2 milyon Lua komutu |
| Çalışma | betik başına dakikada 120 (fazlası atlanır ve bir kez günlüğe yazılır) |
| Bot mesajı | betik başına, konuşma başına dakikada 20; zincirde en çok 2 halka ([3.1](#31-botların-mesajları-ve-döngü-koruması)) |
| Mesaj | betik başına dakikada 30; tepki 60; rol 20; HTTP 30 |
| Hata | art arda 10 hatalı çalışmada betik kapanır |

**Kapalı kutu:**
- Lua 5.4; yalnızca `string`, `table`, `math`, `utf8` ve temel işlevler. **Yok:** `io`,
  `os` (yalnızca `os.time`, `os.clock`), `package`, `require`, `debug`, `coroutine`,
  `load`, `loadstring`, `dofile`, `loadfile`, `string.dump`; `collectgarbage` yalnızca
  `"count"` ile. Kod yalnızca metin olarak yüklenir (derlenmiş Lua kabul edilmez).
- Sınırı aşan çalışma durdurulur; `pcall`/`xpcall` bu hatayı yakalayamaz.
- Lua desenleri (`find`, `match`, `gmatch`, `gsub`) en çok 10 000 baytlık metinde çalışır;
  geri izlemesi aşırı uzayabilecek desenler (ör. uzun metinde `.-.-.-`) reddedilir.
- `__gc` içeren üst tablolar (finalizer) kabul edilmez.
- Betiğin hatası sunucuyu durdurmaz; Rust tarafında da her çalışma ayrı korunur. Hata
  günlüğe yazılır, komutu çalıştıran kişiye “⚠️ Betik bir hata verdi.” gider.
- Betiğin bot hesabı da bir hesaptır: kanal ve rol izinleri ona da uygulanır (ör. yazmanın
  kapalı olduğu kanala yazamaz).

## 6. Panel: düzenleyici, dene, günlük

- **Düzenleyici:** satır numaraları, Tab iki boşluk, **Ctrl+S** kaydeder. Kaydedince betik
  yüklenmeye çalışılır; yüklenemiyorsa hata satırıyla birlikte gösterilir ve betik açık ise
  kapatılır.
- Kaydın altında betiğin **kaydettikleri**: olaylar, komutlar, zamanlayıcılar.
- **İzinler:** verebileceği roller ve izin verilen siteler.
- **Dene:** olay türünü (mesaj, özel mesaj, komut, yeni üye, düğme, zamanlayıcı) ve örnek değeri seçip
  **Çalıştır**. Düzenleyicideki (kaydedilmemiş olabilir) kod uydurma bir olayla çalışır;
  hiçbir mesaj gönderilmez, rol ya da depo değişmez; betiğin yapacakları ve süresi
  listelenir. Depodan okuma gerçek değerleri görür; HTTP isteği gerçekten yapılır.
- **Günlük:** son 300 satır (bilgi, uyarı, hata; olay türüyle). **Temizle** siler.
- Sol listede hata sayısı görünür; art arda hatalar sıfırlanınca kaybolur.

## 7. Örnekler

**Kelime sayacı ve rozet rolü** (Verebileceği roller: “Sohbetçi”):

```lua
magnup.on("message", function(m)
  local k = "say:" .. m.author
  local n = (magnup.store.get(k) or 0) + 1
  magnup.store.set(k, n)
  if n == 100 then
    magnup.role_add(m.author, "Sohbetçi")
    m:reply("🏅 @" .. m.author .. " 100. mesajını yazdı ve Sohbetçi oldu!")
  end
end)
```

**Oylama düğmesi:**

```lua
magnup.command("oyla", "Evet/hayır oylaması", {{name = "soru", type = "string", required = true}}, function(ctx)
  ctx:reply({text = ctx.options["soru"], components = {{type = "row", items = {
    {type = "button", id = "evet", label = "Evet", style = "success"},
    {type = "button", id = "hayir", label = "Hayır", style = "danger"}}}}})
end)

magnup.on("button", function(ctx)
  local k = "oy:" .. ctx.message_id .. ":" .. ctx.user
  magnup.store.set(k, ctx.id)
  ctx:reply_private("Oyun kaydedildi: " .. ctx.id)
end)
```

**Karşılama ve saatlik hatırlatma:**

```lua
magnup.on("join", function(u)
  magnup.send("#genel", "👋 Aramıza hoş geldin @" .. u.name .. "! #kurallar kanalına göz at.")
end)

magnup.every(60, function()
  magnup.send("#oyun-gecesi", "⏰ Bir saat geçti, su içmeyi unutmayın 💧")
end)
```

**Dış bir servisten veri** (İzin verilen siteler: `api.ornek.com`):

```lua
magnup.command("kur", "Döviz kuru", function(ctx)
  local r = magnup.http_get("https://api.ornek.com/kur?para=USD")
  if r.status ~= 200 then return ctx:reply_private("Şu an alınamadı.") end
  local d = magnup.json.decode(r.body)
  ctx:reply("💵 1 USD = " .. d.try .. " TL")
end)
```

## 8. Sık sorulanlar

- **Global değişkenim neden sıfırlanıyor?** Her olay yeni bir ortamda çalışır; `magnup.store`
  kullanın.
- **Betik botların mesajlarını görür mü?** `magnup.on("message", f, {bots = true})` ile evet;
  kendi botununkiler hariç ve zincir sınırıyla ([3.1](#31-botların-mesajları-ve-döngü-koruması)).
- **Özel mesajları görür mü?** Yalnızca kendi botuna yazılanları (`magnup.on("dm", f)`);
  kişiler arasındakileri ve şifreli olanları asla ([3.2](#32-özel-mesajlar)).
- **Betik yerine bot mu yazmalıyım?** Uzun süren işler, büyük veri, dosya ya da her siteye
  ağ erişimi gerekiyorsa evet: [BOT-API.md](BOT-API.md). Sık istenen işler için önce
  [Mağaza](BOT-MAGAZASI.md)'ya bakın.
- **Bir betiğin bot hesabını silebilir miyim?** Botlar sayfası bunu Betikler'e yönlendirir;
  betiği silince hesabı, deposu ve günlüğü de silinir.

Kod: `crates/magnupd/src/scripts.rs` (kapalı kutu, birim testleri), `api_scripts.rs`
(sunucudaki karşılığı), `admin_store.rs` (panel uç noktaları). Uç noktalar:
[PROTOCOL.md §29](../protokol/PROTOCOL.md).
