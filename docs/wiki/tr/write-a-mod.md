---
title: İlk modunu yaz
summary: Adım adım küçük bir mod yap; hangi ajanların seni beklediğini ve ne kadardır beklediğini gösteren bir panel.
order: 19
group: Kendine göre
---

# İlk modunu yaz

"Long wait" adında bir mod yapacaksın. Hangi ajanların seni beklediğini ve ne kadardır beklediğini gösterir, seni onlara götürür, biri çok uzun beklerse haber verir. Koddaki metinler İngilizcedir; Türkçesini 7. adımda eklersin.

[Masaüstü uygulaması](desktop-app.md) ve bir metin düzenleyici gerekir. Hiçbir şey kurman ya da derlemen gerekmez. Biraz JavaScript bilmek işini kolaylaştırır.

![Pencerenin sağında bitmiş mod: "2 waiting", web 12 min, api 3 min](../pictures/long-wait-tr.png)

## 1. İki dosya

Uygulamada **Ayarlar** → **Modlar ve temalar** → **Kurulu** → **Klasörü aç**. Orada `long-wait` adında bir klasör, içinde de şu iki dosyayı oluştur.

`mod.json` modun ne olduğunu söyler:

```json
{
  "format": 1,
  "id": "long-wait",
  "name": "Long wait",
  "about": "Shows which agents wait for you, and for how long.",
  "version": "1.0.0",
  "author": "deniz",
  "panel": {"side": "right", "size": 260},
  "permissions": {"terminals": true}
}
```

`id`, klasörün adıyla aynı olmalıdır.

`main.js` paneli çizer:

```js
weavr.view(() => {
  const list = weavr.terminals().filter((terminal) => terminal.state === "waiting");
  return ui.scroll(
    { pad: 12, gap: 8 },
    ui.text(list.length ? `${list.length} waiting` : "Nobody waits", { weight: "bold" }),
    list.map((terminal) => ui.button(terminal.name, () => weavr.go(terminal))),
  );
});
```

Bir an sonra mod ayarlar sayfasındadır. **Aç** düğmesine bas ve kabul et. Panel orada. Bir ajan seni bekleyince adının olduğu bir düğme belirir; basınca onun terminaline gidersin.

Burada olanlar:

- `weavr.view`, paneli döndüren bir işlev alır. Bir şey değişince Weavr onu yeniden çağırır. Panelin eskidiğini hiçbir zaman söylemen gerekmez.
- `weavr.terminals()` için `terminals` izni gerekir. Adları ve durumları verir, terminalde yazanları asla.
- `weavr.go` yalnızca biri modunda bir şeye bastıktan sonra çalışır. Mod, yazı yazmakta olan birinin önünden pencereyi alamaz.

## 2. Çalışırken değiştir

`main.js` içinde bir sözcüğü değiştir ve kaydet. Panel kendiliğinden yenilenir.

Şimdi bir hata yap: bir ayracı sil ve kaydet. Panel gösterdiğini korur, modun sayfası dosyayı ve satırı söyler. `console.log("hello")` aynı sayfaya yazar. Sayfa, modun adının yanındaki **Ayarlar** ile açılır.

## 3. Ne kadardır beklediğini göster

Her terminalin `since` alanı vardır: ne zamandır bu durumda olduğu. Bu işlevleri `main.js` dosyasının başına koy:

```js
function waiting() {
  const list = weavr.terminals().filter((terminal) => terminal.state === "waiting");
  return list.sort((a, b) => (a.since ?? 0) - (b.since ?? 0));
}

function minutes(terminal) {
  return terminal.since ? Math.floor((Date.now() - terminal.since) / 60000) : 0;
}
```

Her ajan için düğme yerine bir satır çiz:

```js
ui.row(
  { gap: 8, pad: 8, back: "raised", radius: 6, press: () => weavr.go(terminal) },
  ui.sign(terminal.state),
  ui.text(terminal.name, { grow: true, cut: true }),
  ui.text(`${minutes(terminal)} min`, { size: 12, colour: "muted" }),
)
```

Renklerin `raised` ve `muted` gibi adları vardır, böylece panelin her temaya uyar.

## 4. Bir ayar

Kaç dakikadan sonrası çok uzun? Bunu kullanan seçsin. `mod.json` dosyasına ekle:

```json
"settings": [
  {
    "id": "limit",
    "title": "Tell me after",
    "kind": "choice",
    "default": "5",
    "choices": [
      {"id": "2", "title": "2 minutes"},
      {"id": "5", "title": "5 minutes"},
      {"id": "15", "title": "15 minutes"}
    ]
  }
]
```

Weavr ayarı modun sayfasında kendisi çizer. Betikte onu okursun:

```js
const limit = () => Number(weavr.settings().limit);
```

Renk için kullan: `minutes(terminal) >= limit() ? "warning" : "muted"`.

## 5. Bir komut

`mod.json` dosyasına ekle:

```json
"commands": [{"id": "longest", "title": "Go to who waits longest"}]
```

`main.js` dosyasına da:

```js
weavr.on("command", (id) => {
  const [first] = waiting();
  if (id === "longest" && first) weavr.go(first);
});
```

Kullananlar komutu `F1` ile bulur.

## 6. Bir bildirim

Bunun için mod ikinci bir izin ister:

```json
"permissions": {"terminals": true, "notify": true}
```

Kaydedince mod durur: artık kabul ettiğinden fazlasını istiyor. Sayfasında kabul et. Böyle bir güncellemeden sonra kullananlar da aynısını görür; bu yüzden yalnızca gerekeni iste.

```js
const told = new Set();

function look() {
  const late = waiting().find((terminal) => minutes(terminal) >= limit() && !told.has(`${terminal.id} ${terminal.since}`));
  if (!late) return;
  told.add(`${late.id} ${late.since}`);
  weavr.notify(late.name, `Waits for ${minutes(late)} minutes.`);
}

setInterval(look, 20000);
```

`told`, kimin için bildirim gösterildiğini aklında tutar; böylece kimse 20 saniyede bir aynı şeyi duymaz. Zamanlayıcı paneli de yeniden çizdirir, dakikalar doğru kalır.

## 7. İki dil

`mod.json` içindeki her metin, dil başına ayrı yazılabilir:

```json
"name": {"en": "Long wait", "tr": "Uzun bekleyen"}
```

Betikte `weavr.language` değeri `"en"` ya da `"tr"` olur.

## Bitmiş mod

`mod.json`:

```json
{
  "format": 1,
  "id": "long-wait",
  "name": {"en": "Long wait", "tr": "Uzun bekleyen"},
  "about": {
    "en": "Shows which agents wait for you, and for how long.",
    "tr": "Hangi ajanların seni beklediğini ve ne kadardır beklediğini gösterir."
  },
  "version": "1.0.0",
  "author": "deniz",
  "panel": {"side": "right", "size": 260},
  "commands": [
    {"id": "longest", "title": {"en": "Go to who waits longest", "tr": "En uzun bekleyene git"}}
  ],
  "permissions": {"terminals": true, "notify": true},
  "settings": [
    {
      "id": "limit",
      "title": {"en": "Tell me after", "tr": "Şu süreden sonra haber ver"},
      "kind": "choice",
      "default": "5",
      "choices": [
        {"id": "2", "title": {"en": "2 minutes", "tr": "2 dakika"}},
        {"id": "5", "title": {"en": "5 minutes", "tr": "5 dakika"}},
        {"id": "15", "title": {"en": "15 minutes", "tr": "15 dakika"}}
      ]
    }
  ]
}
```

`main.js`:

```js
const told = new Set();

function waiting() {
  const list = weavr.terminals().filter((terminal) => terminal.state === "waiting");
  return list.sort((a, b) => (a.since ?? 0) - (b.since ?? 0));
}

function minutes(terminal) {
  return terminal.since ? Math.floor((Date.now() - terminal.since) / 60000) : 0;
}

const limit = () => Number(weavr.settings().limit);

weavr.view(() => {
  const list = waiting();
  return ui.scroll(
    { pad: 12, gap: 8 },
    ui.text(list.length ? `${list.length} waiting` : "Nobody waits", { weight: "bold" }),
    list.map((terminal) =>
      ui.row(
        { gap: 8, pad: 8, back: "raised", radius: 6, press: () => weavr.go(terminal) },
        ui.sign(terminal.state),
        ui.text(terminal.name, { grow: true, cut: true }),
        ui.text(`${minutes(terminal)} min`, { size: 12, colour: minutes(terminal) >= limit() ? "warning" : "muted" }),
      ),
    ),
  );
});

weavr.on("command", (id) => {
  const [first] = waiting();
  if (id === "longest" && first) weavr.go(first);
});

function look() {
  const late = waiting().find((terminal) => minutes(terminal) >= limit() && !told.has(`${terminal.id} ${terminal.since}`));
  if (!late) return;
  told.add(`${late.id} ${late.since}`);
  weavr.notify(late.name, `Waits for ${minutes(late)} minutes.`);
}

setInterval(look, 20000);
```

## Çalışmazsa

| Gördüğün | Nedeni |
| --- | --- |
| Mod sayfada yok | Klasör, modlar klasörünün hemen içinde değil |
| "Bu modda bir hata var" | Orada yazan dosyaya ve satıra bak |
| "Okunamıyor" | Nedeni arkasında yazar: `mod.json` yok, içinde Weavr'ın bilmediği bir alan var, `id` klasörün adıyla aynı değil ya da bu adda küçük harf, rakam ve `-` dışında bir işaret var |
| Panel boş | Henüz izin verilmedi ya da işlevin hiçbir şey döndürmedi |
| Basınca bir şey olmuyor | Modun sayfasına bak: hataları orada yazar. `weavr.go` ve benzerleri yalnızca bir basıştan hemen sonra çalışır |

## Sırada

- [Mod başvurusu](mod-reference.md)
- [Yayımla](publish.md)
