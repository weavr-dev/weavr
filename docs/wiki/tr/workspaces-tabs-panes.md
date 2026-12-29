---
title: Çalışma alanları, sekmeler ve paneller
summary: Weavr terminallerini nasıl düzenler, onları nasıl yerleştirirsin ve birini kapatınca ne olur.
order: 6
group: Kullanım
---

# Çalışma alanları, sekmeler ve paneller

| Sözcük | Nedir |
| --- | --- |
| **Çalışma alanı** | Sekmeleriyle birlikte bir proje klasörü |
| **Sekme** | Bir iş için birlikte kullandığın paneller |
| **Panel** | Pencerenin tek bir terminali gösteren bölümü |
| **Terminal** | Çalışan bir program; örneğin bir kabuk ya da ajan. Hiçbir panel göstermese de sürer |

Aşağıdaki tuşlar masaüstü uygulamasının ve terminal arayüzünündür. Hepsi [klavye ve fare](keyboard-and-mouse.md) sayfasında.

## Çalışma alanları

Bir klasörü çalışma alanı olarak aç:

- uygulamada: soldaki listenin altındaki **Çalışma alanı aç…** ya da `Ctrl+Shift+O`
- terminal arayüzünde: `Ctrl+B`, sonra `N`
- bir kabuktan:

  ```sh
  weavr workspace open shop
  ```

Sol sütun çalışma alanlarını ve her birindeki terminalleri listeler. Sıra hiçbir zaman kendiliğinden değişmez, bu yüzden neyin nerede olduğunu öğrenirsin. Başka bir yerde dursun istersen bir çalışma alanını ya da sekmeyi oraya sürükle.

Uygulamada çalışma alanına sağ tıklayınca **Listeden çıkar** seçeneği gelir. Weavr o zaman sekmelerini unutur. Klasör ve içindekiler kalır.

![İki çalışma alanı, sabitlenmiş bir terminal ve altında arka plan işi olan bir ajanla sol sütun](../pictures/left-column-tr.png)

### Bir terminali sabitle

Uygulamada bir terminali, hangi çalışma alanında olursa olsun, listenin en üstünde tutabilirsin: sağ tıkla, **En üste sabitle**.

### Terminalin ne için olduğunu yaz

Tek satır; sen, ajanların ve ekip arkadaşların kime soracağını bilir. Uygulamada terminale sağ tıkla ve **Ne için olduğunu yaz…** seçeneğine bas. En çok 160 karakter.

Komutla, Weavr dışındaki bir terminalde:

```sh
weavr session describe api "Mağazanın sunucusu ve veritabanı"
```

## Sekmeler ve paneller

| Bunu yapmak için | Uygulama | Terminal arayüzü: `Ctrl+B`, sonra |
| --- | --- | --- |
| Yeni terminal, hangisi olduğunu seç | `Ctrl+Shift+N` | `C` |
| Kabukla yeni sekme | `Ctrl+Shift+T` | `c` |
| Yan yana böl | `Ctrl+Shift+D` | `%` |
| Alt alta böl | `Ctrl+Shift+E` | `"` |
| Tek paneli göster, geri dön | `Ctrl+Shift+Z` | `z` |
| Başka bir panele geç | `Ctrl+Alt+` ok | ok |
| Numarasıyla bir sekmeye git | `Ctrl+1` ile `Ctrl+9` arası | `1` ile `9` arası |

Boyutlarını değiştirmek için iki panel arasındaki kenarı sürükle.

### Bir paneli ya da sekmeyi taşı

Uygulamada bir terminali başka birinin yanına koyabilir ya da ona kendi sekmesini verebilirsin. Programı bu sırada sürer.

<!-- picture: Taşınan bir panel: alacağı yer başka bir panelin yanında boyalı -->

Bir paneli başlığından, bir sekmeyi adından tutup sürükle. Alacağı yer boyanır, imlecin yanındaki yazı da ne olacağını söyler.

| Buraya bırak | Ne olur |
| --- | --- |
| Bir panelin üzerine | O panelin yanına gider: soluna, sağına, üstüne ya da altına, en yakın olan yana |
| Birkaç paneli olan bir sekmede en dış kenara | Hepsinin yanına gider |
| Sekme sırasında çizginin olduğu yere | Panel kendi sekmesi olur, sekme o sıraya geçer |

- Başka bir sekmenin içine koymak için onun üzerinde biraz bekle. Öne gelir, sen de panellerine doğru sürüklemeye devam edersin.
- Sekme bütün panellerini yanında götürür. Öndeki sekme kendi panellerinin arasına giremez: önce başka bir sekmenin üzerinde bekle.
- Bırakmadan önce `Esc`: her şey olduğu yerde kalır.
- Bir panel çok küçülecekse **Burada yeterli yer yok** yazar ve hiçbir şey değişmez. Başka çalışma alanına bir şey taşınmaz, tek başına gösterilen bir panelin yanına da bir şey konmaz.
- Programlar yeni boyutlarını ancak sen bırakınca alır.

**Fare olmadan:** `Ctrl+Shift+Y` paneli eline alır, terminalin menüsündeki **Taşı…** da öyle. Bütün bir sekme için sekmenin menüsündeki **Taşı…** seçeneğini kullan. Oklar yeri seçer, `PageUp` ve `PageDown` başka bir sekmeyi gösterir, `Enter` oraya bırakır, `Esc` olduğu yerde bırakır.

Terminalin menüsünde kısa yollar da vardır, bir şeyi değiştirecek olanlar görünür: **Kendi sekmesine al**, **Sola taşı**, **Sağa taşı**, **Yukarı taşı** ve **Aşağı taşı**.

**Yanlışlıkla mı taşıdın?** Kısa bir ileti nereye gittiğini söyler ve yaklaşık 8 saniye boyunca **Geri al** düğmesini gösterir. Sonrasında komut listesindeki **Son taşımayı ya da kapatmayı geri al** onu yine eski yerine koyar; ta ki bir panel açılana, kapanana, taşınana ya da boyutu değişene, ya da sen başka bir çalışma alanına geçene kadar.

### Bir sekmeyi sabitle

Hep gereken bir sekmeyi sabitleyebilirsin: üzerine sağ tıkla, **Sekmeyi sabitle**.

- Uygulamada aynı menüdeki **Sekmenin sabitlemesini kaldır** bunu geri alır. İkisi de komut listesinde ve sekmesinde tek başına duran bir panelin menüsünde de vardır.
- Terminal arayüzünde `Ctrl+B` ve büyük `P` aynısını yapar ve yeniden basınca geri alır; menüsündeki **Sabitlemeyi kaldır** da öyle.

Sabitlenmiş sekmeler bütün öbürlerinden önce durur. Terminal arayüzünde adlarının önünde bir işaret vardır. Uygulamada küçüktürler ve sonuncusunun arkasında ince bir çizgi durur. Küçük sekme programının işaretini, adının iki harfini, programın ne yaptığını ve ekip arkadaşların ulaşabiliyorken bir göz gösterir. Kalanını okumak için üzerine gel.

- Sabitlenmiş bir sekme kapanmaz: ne bir tuşla ya da tıklamayla, ne arka plana alınarak, ne biten öbür sekmelerle birlikte, ne de içindeki bir yardımcı bittiği için. Kapatmayı denersen Weavr sabitlenmiş olduğunu söyler. Uygulamada bu iletide **Sabitlemeyi kaldır** düğmesi vardır, sekmenin menüsündeki **Arka plana al** ve **Sekmeyi kapat** da seçilemez.
- Birkaç paneli varsa sonuncusuna kadar kapatabilirsin.
- Programı bitebilir ya da onu sen bitirirsin. Sekme kalır ve bunu gösterir. İçinde hiç terminal kalmadıysa çalışma alanı yeniden açılınca gider.
- Başka bir sekmeyi iki sabitlenmiş sekmenin arasına sürüklersen o da sabitlenir. Sabitlenmiş birini sabitlenmemiş bir sekmenin ötesine sürüklersen artık sabitlenmiş değildir. Uygulamada imlecin yanında **Sabitlenir** ya da **Sabitlemesi kalkar** yazar, **Geri al** da yerini ve sabitlemesini geri verir.

## İşaretler ne demek

Terminal arayüzü bu işaretleri kullanır; uygulama aynısını kendi simgeleri ve sözcükleriyle gösterir.

| İşaret | Anlamı |
| --- | --- |
| `!` | Seni bekliyor |
| `✓` | Bitirdi |
| `✗` | Hatayla ya da hayırla bitti |
| `–` | Bitti |
| `…` | Çalışıyor |
| `&` | Arka planda iş |
| `·` | Yeni bir şey yok |
| `●` | Bir ekip arkadaşın ulaşabilir |
| `▲` ya da `^` | Sabitlenmiş sekme, terminal arayüzünde |

## Kapat, arka plana al, bitir

Bunlar üç ayrı şeydir.

- **Paneli kapat** (`Ctrl+Shift+W`, ya da `Ctrl+B` ve `x`). Hiçbir şey yapmayan kabuk ya da ajan biter. İçinde süren bir iş varsa Weavr sorar: bitsin mi, arka planda çalışmaya devam mı etsin.
- **Arka plana al** (panelin menüsünde, ya da `Ctrl+B` ve büyük `B`). Panel gider, program sürer. Onu sol sütunda yeniden bulursun.
- **Programı bitir** (`Ctrl+Shift+X`, ya da `Ctrl+B` ve `X`). Program durur.

Yanlışlıkla mı kapattın? Hemen **Kapatmayı geri al**: `Ctrl+B` ve `u`, ya da beliren kısa ileti. Uygulamada yaklaşık 8 saniyen var.

Uygulamada kapatma için **Hep sor** seçebilirsin: **Ayarlar** → **Terminaller**. Terminal arayüzünde: **Ayarlar** → **Terminaller** → **Kapatmadan önce hep sor**.

## Bir program bitince

Paneli kalır; son ekranı, nasıl bittiğini ve **Yeniden başlat** düğmesini gösterir. Claude Code için **Devam et** de vardır, aynı konuşmayı sürdürür. Son ekran yalnızca yerel servis çalıştığı sürece saklanır.

## Yardımcı terminaller

Bir ajan başka terminaller başlatabilir, örneğin ikinci bir ajan. Böyle bir yardımcı, onu başlatan terminalin altında durur. Hatasız bittikten yaklaşık 30 saniye sonra listeden kendiliğinden çıkar.

## Sırada

- [Ajanlar](coding-agents.md)
- [Ayarlar](settings.md)
