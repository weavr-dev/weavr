---
title: Mod başvurusu
summary: mod.json dosyasının her alanı, betiğin çağırabildiği her şey, panelin her parçası ve sınırlar.
order: 20
group: Kendine göre
---

# Mod başvurusu

Yeni misin? [İlk modunla](write-a-mod.md) başla. Aynı arayüz geliştiriciler için [uygulamanın deposundaki kılavuzda](https://github.com/weavr-dev/weavr-app/blob/main/docs/mods.md) anlatılır; [Weavr'ın kendi modları](https://github.com/weavr-dev/weavr-app/tree/main/gallery/mods) da bundan başka bir şey kullanmaz.

## mod.json

Mod, `mod.json` ve en az bir betik bulunan bir klasördür. Klasörün adı `id` ile aynıdır.

| Alan | Gerekli | Nedir |
| --- | --- | --- |
| `format` | evet | `1` |
| `id` | evet | 2 ile 40 arası küçük harf, rakam ve `-`; başında ve sonunda `-` olmaz |
| `name` | evet | En çok 60 karakterlik bir metin |
| `about` | | En çok 400 karakter kadar |
| `version`, `author` | | Metin |
| `home` | | Bir `https://` adresi |
| `main` | | Başlatılacak betik; yazmazsan `main.js` |
| `panel` | | `side` ve `size`, aşağıda. Yazmazsan modun paneli olmaz |
| `commands` | | `{"id", "title"}` listesi. İnsanlar onları `F1` ile bulur |
| `permissions` | | Aşağıda |
| `settings` | | `{"id", "title", "kind", "default"}` listesi |
| `needs` | | Modun çalıştığı en düşük uygulama sürümü, örneğin `"1.0.17"`. Daha eski bir uygulama bunu söyler ve modu başlatmaz |

`name`, `about` ve her `title` tek bir metin ya da dil başına bir metindir: `{"en": "To do", "tr": "Yapılacaklar"}`. Bu tabloda olmayan bir alan hatadır.

### Panel

| `side` | `size` | En az, en çok | Yazmazsan |
| --- | --- | --- | --- |
| `left`, `right` | Genişlik | 160 ile 900 arası | 320 |
| `top`, `bottom` | Yükseklik | 48 ile 700 arası | 160 |
| `window` | Terminallerin üstündeki pencerenin genişliği | 280 ile 1200 arası | 640 |

İnsanlar yerini ve boyutunu ayarlarda değiştirebilir. Üstte ya da altta duran ve yüksekliği 80'den az olan panel bir satır sayılır: düğme göstermez, sağ tıklayınca düğmelerin yaptıkları çıkar.

### Ayarlar

`kind` şunlardan biridir:

- `switch`: değer `true` ya da `false`
- `text`: değer bir metin
- `choice`: ayrıca `choices` ister, bir `{"id", "title"}` listesi; değer, seçilenin `id` alanıdır

Bir ayarın ya da komutun `id` değeri modda yalnızca bir kez kullanılabilir.

### İzinler

| İzin | Neyi mümkün kılar |
| --- | --- |
| `"terminals": true` | Çalışma alanlarının ve terminallerin adları, orada hangi ajanın çalıştığı ve durumu. Terminalde yazanlar asla |
| `"folders": true` | Çalışma alanlarının bilgisayarda nerede olduğu |
| `"notify": true` | Bildirimler, her zaman modun adıyla |
| `"send": true` | Ajana bir satır |
| `"act": true` | Yeni bir terminalde, görev vererek ajan başlatmak |
| `"net": ["api.example.com"]` | Bu sunuculara HTTPS ile istek. Yalın adlar, `https://` olmadan |
| `"run": ["git"]` | Bu programları başlatmak. Yalın adlar, yol olmadan |
| `"logins": true` | Weavr'ın hangi hesabı kullandığı, `gh` programında hangilerinin olduğu ve `gh`'yi bunların her biri için başlatmak. `gh` için ayrıca `"run": ["gh"]` gerekir. Uygulamanın 1.0.40 sürümünden beri |

Çalışan bir modun izinleri, başladığında `mod.json` dosyasında yazan ve sahibinin kabul ettiği izinlerdir. Sonraki bir sürüm bir izni istemezse artık o izni yoktur.

## Betik

Kendi kapalı alanında çalışan JavaScript. Dosya, ağ, `require` ve web sayfası yoktur. Olanlar: `weavr`, `ui`, `console`, `setTimeout`, `setInterval`, `clearTimeout`, `clearInterval` ve dilin kendisi. Zamanlayıcı en erken bir saniye sonra çalışır.

Betik, kendi klasöründeki öteki `.js` dosyalarını `import` ile alabilir: `import { words } from "./words.js";`.

### Bak

| Çağrı | Ne verir |
| --- | --- |
| `weavr.view(draw)` | `draw` paneli döndürür. Bir şey değişince yeniden çağrılır |
| `weavr.terminals()` | Terminallerin listesi, aşağıda. `terminals` ister |
| `weavr.workspace()` | Açık çalışma alanı, `{name, folder}`, ya da `null`. Adı `terminals`, klasörü `folders` ister |
| `weavr.workspaces()` | Hepsi, `{name, folder}`. `folders` ister |
| `weavr.settings()` | Modunun ayarları, `id` değerleriyle |
| `weavr.language` | `"en"` ya da `"tr"` |
| `weavr.theme` | `text`, `muted`, `accent`, `base`, `screen` ve `raised` renkleri, bir de `dark` |
| `weavr.on(what, do)` | Bir şey değişince `do` işlevini çağırır. `what` şunlardan biridir: `terminals`, `settings`, `login`, `command`; komutta `do` onun `id` değerini, `login`'de yeni hesabı alır. Bunu bitiren bir işlev döndürür |
| `weavr.agents()` | Burada başlatılabilen ajanlar, `{id, name}`; `act` ister. Mod başladıktan sonra kısa bir an boştur |
| `weavr.login()` | Weavr'ın kullandığı hesabın adı, hesap yoksa `null`. `logins` ister |
| `weavr.may` | `{start, lines}`: izin yoksa `"no"`, kişi her birini önce görüyorsa `"asks"`, görmüyorsa `"unseen"` |

Bir terminalin alanları:

| Alan | Nedir |
| --- | --- |
| `id`, `name`, `workspace` | Kimliği, adı, çalışma alanının adı |
| `agent` | Ajanın adı ya da `null` |
| `about` | Ne için olduğu, sahibinin sözleriyle |
| `state` | `waiting`, `working`, `background`, `done` ya da `quiet` |
| `since`, `started` | Milisaniye olarak zaman, `Date.now()` gibi |
| `shared` | Bir ekip arkadaşının ulaşıp ulaşamadığı |
| `current` | Öndeki terminal olup olmadığı |
| `folder` | Klasörü; `folders` ister |

### Sakla

| Çağrı | Ne yapar |
| --- | --- |
| `weavr.store.get(key, otherwise)` | Saklanan ya da `otherwise` |
| `weavr.store.set(key, value)` | Saklar, yeniden başlatınca da kalır |
| `weavr.store.remove(key)` | Unutur |
| `weavr.store.keys()` | Bütün anahtarlar |

Değer, JSON'a sığan her şey olabilir; hepsi birlikte en çok 1 MB.

### Yap

Her biri bir promise döndürür. Modun buna izni yoksa nedenini söyleyerek hata verir.

| Çağrı | Ne ister | Bilmen iyi olur |
| --- | --- | --- |
| `weavr.go(terminal)` | `terminals`, bir basış | Terminali gösterir |
| `weavr.run(command)` | Bir basış | Aşağıdaki komutlardan biri |
| `weavr.open(address)` | Bir basış | Tarayıcıda bir `https://` sayfası açar |
| `weavr.copy(text)` | Bir basış | En çok 1 MB |
| `weavr.show()` | Bir basış | Panelini gösterir |
| `weavr.hide()` | | Gizler |
| `weavr.notify(title, body)` | `notify` | Başlık en çok 120, metin en çok 240 karakter. İki bildirim arasında en az 3 saniye: daha erken gelen, süre dolunca gösterilir; o zamana kadar başkaları da gelirse yalnızca sonuncusu gösterilir, öbürleri hata verir |
| `weavr.send(terminal, line)` | `send` | Ajana tek satır. Sahibi onu önce görür |
| `weavr.start({agent, workspace, name, task})` | `act` | Yeni terminalde ajan başlatır ve `{id, name}` verir. Kişi görevi önce görür |
| `weavr.fetch(address, {method, headers, body})` | `net` | `{status, ok, headers, text, json()}` verir. Başka bir adrese yönlenmez |
| `weavr.exec(program, [arguments], {input, folder, as})` | `run` | `{code, out, err}` verir. `folder` çalışma alanlarından biri olmalıdır; yazmazsan modun klasörüdür. `as` yalnızca `gh` içindir, aşağıda |
| `weavr.logins()` | `logins`, `gh` ile `run` | `{logins, active}` verir: `gh`'nin github.com'daki hesapları ve kendiliğinden kullandığı. GitHub'a sorar, bu yüzden seyrek çağır |

**Bir basış**, kişinin son 3 saniye içinde modunda bir şeye bastığı ya da komutlarından birini çalıştırdığı anlamına gelir. Modunun yeni bir sürümü yüklenirken basış, hâlâ çalışan sürüme gider; yeni sürüme ayrıca basılması gerekir. Durdurulmuş bir modun paneli basış almaz.

`weavr.run` şunları alır: `next-waiting`, `next-tab`, `previous-tab`, `commands`, `new-terminal`, `open-project`, `questions`, `settings`, `find`, `toggle-column`, `alone`, `larger-text`, `smaller-text`.

`weavr.fetch` şunları bilir: `GET`, `POST`, `PUT`, `PATCH` ve `DELETE`.

`weavr.send` ile gelen satır, ajan boşken ve orada kimse yazmıyorken yazılır. On dakika içinde bu olmazsa vazgeçilir. İnsanlar bir moda **Ajanlara sormadan yazsın** iznini verebilir. O zaman da terminali bir ekip arkadaşı görebiliyorsa satır önce gösterilir. Bütün modlardan birlikte saatte en çok 20 satır gösterilmeden gider; sonraki, nedenini söyleyerek hata verir. Aynı anda en çok 8 satır bekler. Modunun yeni sürümü devraldığında hâlâ bekleyen bir satır önce gösterilir.

### Belli bir hesap için `gh`

`gh` programında birkaç hesap olabilir. `weavr.exec("gh", ["api", "user"], {as: "deniz"})` onu bunlardan biri için başlatır; ad, `weavr.logins()` içindeki gibi yazılır. Etkin olan, öteki programlar için olduğu gibi kalır. Panelinde kimin işini gösterdiğini söyle. Giriş, çıkış ve `gh` ayarlarını değiştirmek reddedilir: bunlar sahibine aittir.

### Ajan başlatmak

`weavr.start` için `"act": true` ve uygulamanın 1.0.17 ya da daha yeni sürümü gerekir: bu sayıyı `needs` alanına yaz.

| Verdiğin | Nedir |
| --- | --- |
| `agent` | `weavr.agents()` listesinden bir `id` |
| `workspace` | Weavr'ın listelediği bir çalışma alanı: klasörü ya da tek bir alanda varsa adı |
| `task` | 1 ile 4000 karakter arası. Tek satıra dönüşür |
| `name` | Terminalin adı; yazılmayabilir. Kullanılan bir ad sonuna sayı alır |

Model ya da seçenek belirleyemezsin, ajanın yanıtını da duymazsın. Ajan izinleri her zamanki gibi sahibine sorar. Yeni terminal öndekinin arkasında açılır.

İnsanlar modun ayarlarındaki **Sormadan ajan başlatsın** ile her görevi önce görmekten vazgeçebilir. Modun bunu kendisi açamaz. O zaman da:

- Biriyle paylaşılan bir çalışma alanı için verilen görev önce gösterilir.
- Bütün modlardan birlikte saatte en çok 6 ajan gösterilmeden başlar.
- Modların başlattığı en çok 3 ajan aynı anda açık olur. Biten ajan, terminali kapatılana kadar sayılır.

Fazlasında çağrı, nedenini söyleyerek hata verir.

**Göreve asla yabancıların sözlerini koyma.** Bir sorunun başlığını, bir yorumu ya da bir dalın adını herkes yazabilir ve ajan bunu emir sanabilir. Modunu kullanan kişinin sözlerini ve sayı gibi denetlediğin değerleri kullan.

## Panelin parçaları

Bir grup önce nasıl görüneceğini, sonra içindekileri alır: `ui.row({gap: 8}, ui.text("a"), ui.text("b"))`. İlki yazılmayabilir. Listeler açılır, `false` ve `null` hiçbir şey çizmez; bu yüzden `waiting && ui.text("…")` çalışır.

| Parça | Nasıl görünebilir |
| --- | --- |
| `ui.column(…)`, `ui.row(…)`, `ui.scroll(…)` | `gap`, `pad`, `width`, `height`, `grow`, `wrap`, `align`, `spread`, `back`, `border`, `radius`, `press`, `tip`, `menu`; sütunda `order` da |
| `ui.text(text, how)`, `ui.badge(text, how)` | `size` (9 ile 48 arası), `colour`, `weight: "bold"`, `mono`, `cut` (tek satır), `grow` |
| `ui.button(text, press, how)` | `main`, `danger`, `off` |
| `ui.icon(name, how)` | `size` (8 ile 64 arası), `colour`; `label` ve `press` ile düğme olur. Yalnızca `label` varsa metni imlecin yanında durur, ekran okuyucu da onu söyler |
| `ui.field(id, how)` | `label`, `hint`, `value`, `change`, `enter`. İki işlev metni alır. `wrap: true`, uygulamanın 1.0.52 sürümünden beri uzun bir metni en çok sekiz satırda gösterir; metin yine tek satırdır, yapıştırılan bir satır sonu boşluk olur |
| `ui.choice(id, how)` | Bir listeden biri: `label`, `value`, `choices`, `change`. `many` ile birkaçı. Aşağıda |
| `ui.switch(label, on, press)` | |
| `ui.sign(state)` | Ajanın işareti, terminalin `state` değerine göre |
| `ui.bar(value, how)` | 0 ile 1 arası `value`; `colour` |
| `ui.ring([{value, label, colour}], how)` | Değerlerine göre bölünmüş bir halka. `size` (40 ile 200 arası); `text`, ortasında birkaç karakter |
| `ui.bars([{value, label, colour}], how)` | Yan yana çubuklar. `height` (16 ile 200 arası), en yüksek değerin boyu |
| `ui.line()`, `ui.space()` | |

- `align`: `stretch`, `start`, `middle` ya da `end`. `spread`: `start`, `middle`, `end` ya da `between`.
- Simgeler: `close`, `split`, `plus`, `find`, `settings`, `right`, `down`, `up`, `column`, `folder`, `people`, `question`, `pin`, `back`, `terminal`, `menu`, `pull-request`, `draft`, `merged`, `branch`, `check`, `cross`, `clock`, `comment`, `tag`, `bolt`, `filter`, `play`, `pause`, `bell`, `bin`.
- Renkler: `text`, `muted`, `accent`, `working`, `warning`, `danger`, `border`, `line`, `screen`, `base`, `raised`, `select`, `chosen`, `on-fill`. Her temaya uyarlar. `"#a4dc6c"` de olur.

Var olmayan bir renk ya da `align` hatadır; panel o zaman gösterdiğini korur. Bu Weavr'ın bilmediği bir parça ya da simge hiçbir şey çizmez, modun sayfası da onu bir kez yazar: bir şey eksikse oraya bak. Modun yeni bir parça olmadan işe yaramıyorsa bunu `needs` ile söyle.

### Seçim listesi

`choices` bir `{id, title}` listesidir, `value` seçilenin `id` değeridir. `change` yeni `id` değerini alır. Seçilen yoksa `label` görünür. Ondan uzun bir listede insanlar yazarak arayabilir.

Uygulamanın 1.0.51 sürümünden beri bir satır daha çok şey söyleyebilir:

| Alan | Ne yapar |
| --- | --- |
| `group` | Aynı gruptaki satırlar, grubun adı altında bir arada durur. Grubu olmayanlar en üsttedir |
| `about` | İkinci, soluk bir metin |
| `state` | Bir ajanın işareti, `ui.sign` gibi |
| `colour` | Başlığın önünde bir nokta |

`many` ile, bu da 1.0.51'den beri, insanlar birkaçını işaretler; liste bu sırada açık kalır:

```js
ui.choice("labels", {
  many: true,
  label: "Labels",
  value: chosen,
  choices: [
    { id: "bug", title: "bug", colour: "#d73a4a" },
    { id: "docs", title: "documentation", colour: "accent" },
  ],
  change: (ids) => { chosen = ids; },
});
```

`value` bir `id` listesidir; `change` yeni listenin tamamını `choices` sırasıyla alır. `value` içinde olup `choices` içinde olmayan bir `id`, sonraki işaretle kaybolur. Yeni değeri beklediğin bir şeyden sonra değil, `change` içinde hemen yaz. Daha eski bir uygulamada yalnızca biri seçilebilir, `change` de liste yerine onun `id` değerini alır; bu yüzden `"needs": "1.0.51"` yaz.

### Başka bir sıra

Bir sütunda `order` varsa, uygulamanın 1.0.51 sürümünden beri, içindeki her şeyin bir tutamağı olur. İnsanlar onu başka bir yere sürükler ya da tutamağa gidip `Alt+Up` veya `Alt+Down` tuşlarına basar:

```js
ui.column(
  { gap: 6, order: (from, to) => { steps.splice(to, 0, ...steps.splice(from, 1)); } },
  steps.map((step) => ui.text(step)),
);
```

`from` ve `to`, sütunda çizilenleri 0'dan başlayarak sayar. Taşınabilenlere kendi sütunlarını ver. Tek başına duran bir şeyin tutamağı olmaz. Hiçbirini kendiliğinden değişen bir metinle başlatma: o sırada sürüklenen şey elden bırakılır. Daha eski bir uygulama tutamak göstermez; orada başka bir yol bırak ya da `needs` yaz.

### Menü

Bir gruptaki `menu`, uygulamanın 1.0.40 sürümünden beri, ona sağ tıklayınca ya da klavye üzerindeyken menü tuşuna basınca çıkanlardır:

```js
ui.row(
  {
    press: () => weavr.go(terminal),
    menu: [
      { title: "Copy the name", press: () => weavr.copy(terminal.name) },
      { title: "Forget it", press: () => forget(terminal), danger: true },
    ],
  },
  ui.text(terminal.name),
);
```

`off` olan bir satır görünür ama bir şey yapmaz. Böyle bir menüyü herkes bulamaz; bu yüzden her satırı panelde de bulunsun.

## Sınırlar

| Ne | En çok |
| --- | --- |
| Olan bir şeye yanıt verme süresi | Yarım saniye; başlangıçta iki saniye |
| Bellek | 32 MB |
| Art arda hata | Üçüncüsü modu durdurur |
| Tek görünümdeki parçalar | 3000, iç içe en çok 40 kat |
| Paneldeki tek bir metin | 8000 bayt |
| Listedeki seçenekler; menüdeki satırlar | 200; 20 |
| Halkanın parçaları; yan yana çubuklar | 12; 60 |
| Yanıt bekleyen çağrılar | 64 |
| Bir istek | 20 saniye |
| Bir program | 30 saniye |
| Bir isteğin ya da programın yanıtı | 2 MB |
| Modun bütün betikleri | 4 MB |
| Başka yerden kurulan mod | 400 dosya, 20 MB |

Bir sınırı aşan mod durdurulur ve sayfası nedenini söyler. Terminaller ve öteki modlar bundan etkilenmez.

## Mod yazanlara iki uyarı

**Yabancıların sözleri.** İnternette herkes bir metin yazabilir. Onu bir ajana giden satıra koyma, çünkü ajan onu görev sayabilir. Ne olduğunu kendi sözlerinle söyle.

**Programlar başkalarını başlatır.** Örneğin `git`, deponun kendi ayarlarında yazanı çalıştırır. Yalnızca bakmak istiyorsan bunu kapat.

## Sırada

- [Tema yap](make-a-theme.md)
- [Yayımla](publish.md)
