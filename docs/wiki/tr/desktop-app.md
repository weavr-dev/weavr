---
title: Masaüstü uygulaması
summary: Uygulamaya bir tur. Soldaki liste, sekmeler ve paneller, bildirimler ve pencereyi kapatınca süren işler.
order: 5
group: Kullanım
---

# Masaüstü uygulaması

Uygulama Windows 10 ve 11 için erken bir sürüm, macOS için bir önizlemedir. `weavr` komutuyla aynı çalışma alanlarını, aynı terminalleri gösterir. Nasıl kurulacağı [Weavr'ı kur](install.md) sayfasında, ilk adımlar [ilk on dakika](first-steps.md) sayfasında.

Buradaki resimler Windows'tan. Mac'te kısayollar aynıdır, `Cmd` ile bildiklerin de çalışır: bkz. [klavye ve fare](keyboard-and-mouse.md).

Linux için henüz uygulama yok. Orada Weavr terminalde çalışır: bkz. [terminal arayüzü](terminal-interface.md).

![Bölümleri numaralanmış pencerenin tamamı](../pictures/parts-of-the-window-tr.png)

## Pencerenin bölümleri

1. **Terminal listesinde** bütün çalışma alanları ve ajanları, en üstte de sabitlenmiş terminaller durur. Her ajanın ne yaptığını ve işini ne kadar önce bitirdiğini bir işaret ve bir sözcük söyler.
2. **Sekmeler** panellerin üstündedir. `Ctrl+1` ile `Ctrl+9` arası onlara götürür.
3. **Paneller** terminalleri gösterir. Panelin başlığında terminalin adı ve bir menü vardır.
4. **Ara ya da komut çalıştır**, `F1` gibi komut listesini açar.
5. **Ekip paylaşımları**, ekip arkadaşlarının seninle paylaştıklarıdır.

### Liste neyi gösterir

Başlangıçta listede yalnızca ajanlar vardır. Kabuklar ve öteki programlar sekmelerdedir; sabitlediklerin ve sekmesi olmayanlar listede de durur. Bütün terminalleri orada görmek için [ayarlarda](settings.md) **Listede yalnız ajanlar** seçeneğini kapat.

**Listede yalnız başlıklar** her terminale tek satır bırakır: işareti, simgesi ve adı. Kalanı üzerine gelince görünür.

Bir ajan aynı anda üçten çok komut, izleyici ya da alt ajan yürütüyorsa bunlar, hangisinden kaç tane olduğunu söyleyen tek satırda toplanır. Tek tek görmek için satıra bas, kapatmak için bir daha bas. Sayı ayarlardadır.

### Terminallere daha çok yer

`Ctrl+Shift+B` ya da terminal listesinin üstündeki düğme listeyi küçültür. Geriye her terminal için bir işaretin durduğu bir şerit kalır; kimin seni beklediğini yine görürsün. Üzerine gelince bütün liste terminallerin üstüne açılır, hiçbirinin boyutu değişmez. Üstündeki **Açık kalsın** düğmesi ona yeniden kendi yerini verir.

Şeridin simge mi yazı mı göstereceğini ya da hiçbir şeyin kalmamasını [ayarlarda](settings.md) seçersin.

### Pencerenin bölümlerini istediğin yere koy

Terminallerinin yanında duranlar başka bir kenarda da durabilir. Terminallerin ve sekmeleri olduğu gibi kalır.

| Bölüm | Nerede durabilir |
| --- | --- |
| Terminal listesi | Solda ya da sağda |
| Bir [modun](mods-and-themes.md) paneli | Solda, sağda ya da altta |
| [Ekip mesajları](team-messages.md) | Solda ya da sağda, ya da baştaki gibi terminallerin önünde |

**Fareyle:** bölümü pencerenin bir kenarına doğru sürükle. Listeyi üstündeki işaretten ve addan, mesajları başlığından, bir paneli adından tut. Küçük duran bölüm, ondan geriye kalandan tutulur. Alacağı yer boyanır, imlecin yanındaki yazı da ne olacağını söyler. Başka bir yere bırakırsan ya da bırakmadan önce `Esc` tuşuna basarsan hiçbir şey değişmez. Programlar yeni boyutlarını ancak sen bırakınca alır.

Alttaki bir panelde ad yazmaz. Onu üç noktalı düğmesinden ya da düğmelerinin altındaki boş yerden sürükle.

**Menüsüyle:** bölümün üstündeki üç noktaya bas, ya da oraya veya küçük duran bölümden geriye kalana sağ tıkla.

| Bunu seç | Ne olur |
| --- | --- |
| **Taşı…** | Oklar kenarı seçer, `Enter` oraya bırakır, `Esc` olduğu yerde bırakır |
| **Sola koy**, **Sağa koy** | Hemen o kenara geçer |
| **Alta koy** | Aynısı, bir modun paneli için |
| **Terminallerin önüne koy** | Mesajlar yine terminallerin önünde açılır |
| **Küçült** | Listeden bir işaret şeridi, panelden iki harf, mesajlardan yeni mesaj sayısını gösteren bir işaret kalır |
| **Açık kalsın** | Küçük duran bölüm yeniden kendi yerini alır |
| **Gizle** | Panel ya da mesajlar gider. Panel listedeki **Modlar** altından, mesajlar `Ctrl+Shift+M` ile eski yerine geri gelir |
| **Kenarları alışılmış yerlerine koy** | Aşağıda anlatılıyor |

Küçük duran bir bölümün üzerine gelince ya da ona basınca terminallerin üstüne açılır. Pencerede bir bölüm için yer yoksa, yer açılana kadar kendiliğinden küçük durur.

**Fare olmadan:** komut listesinde aynıları vardır. Bölümün adını yaz, örneğin "ekip mesajları".

**Yanlışlıkla mı taşıdın?** Kısa bir ileti bölümün nereye gittiğini söyler ve yaklaşık 8 saniye boyunca **Geri al** düğmesini gösterir. Sonrasında komut listesindeki **Son taşımayı ya da kapatmayı geri al** onu yine eski yerine koyar; ta ki kenarlarda başka bir şey değiştirene kadar.

**Kenarları alışılmış yerlerine koy** bu menülerin her birinde ve komut listesinde vardır. Liste yeniden solda durur, teman onu küçültmüyorsa açık olarak; mesajlar terminallerin önünde açılır, her panel de temanın ya da modunun istediği yere geçer; gizlediklerin de geri gelir. Bu da geri alınabilir.

## Komut listesi

`F1` ya da `Ctrl+Shift+P`. Bir adın parçasını yaz: komut, terminal, çalışma alanı ya da sekme. Enter oraya gider ya da onu yapar. Komutun tuşu yanında yazar.

Sözcüğü tam bilmen gerekmez. "zoom" bir paneli tek göstermeyi, "öldür" programı bitirmeyi bulur.

## Terminallerle çalış

**Yenisini aç:** sekmelerin solundaki **+** ya da `Ctrl+Shift+N`. Bir kabuk ya da ajan, bir de nerede açılacağını seç.

Listedeki ya da panelindeki terminale sağ tıklayınca onunla yapabileceğin her şeyin olduğu menü açılır: yeniden adlandır, ne için olduğunu yaz, sabitle, paylaş ya da paylaşımı bitir, metin bul, arka plana al, kapat.

**Taşı:** bir paneli başlığından tutup başka birinin yanına ya da sekme sırasına sürükle. `Ctrl+Shift+Y` aynısını oklarla yapar. Bir panelin ya da sekmenin nereye gidebileceği [çalışma alanları, sekmeler ve paneller](workspaces-tabs-panes.md) sayfasında.

**Bul:** `Ctrl+Shift+F` terminalin yazdıklarında arar, yukarıda kalanlarda da.

**Geri git:** tekerleği çevir ya da terminalin sağ kenarındaki çubuğu sürükle. Çubuk, yukarıda kalan bir şey olunca belirir. Bütün ekranı kaplayan bir program geriye bir şey bırakmaz, onda çubuk yoktur.

Sen yukarıdayken terminalin sağ altındaki bir düğme ne kadar yukarıda olduğunu söyler, örneğin "99 satır yukarıda". Ona basınca yeniden en yeni satırdasın, sonra gelenler de göz önünde kalır.

**Önceki istekler:** Claude Code, Codex ve Antigravity'de son isteklerinin bu çubukta küçük işaretleri olur, en çok 20 tane. İsteğin nasıl başladığını okumak için işaretin üzerine gel, oraya gitmek için tıkla. Terminalin menüsündeki **Önceki istekler…** aynılarını listeler. OpenCode'da, bir de ajan bütün ekranı kaplarken işaret yoktur. Weavr'da Claude Code bunu ancak [ayarlardan](settings.md) **Konuşma geçmişi çubuğu**'nu kapatırsan ya da `/tui fullscreen` yazarsan yapar; ikincisinde terminalin başlığında **Geçmiş çubuğu kapalı** yazar.

**Sabitlenen satırlar:** bir satırı sonra yeniden bulmak için sabitle. Üzerine gelip terminalin menüsünden **Bu satırı sabitle**'yi seç ya da satırda bir şey seçip `Ctrl+Shift+H`'ye bas. Çubukta yuvarlak bir işareti olur. Aynısı sabitlemeyi kaldırır. Menüdeki **Sabitlenen satırlar…** hepsini listeler. Her programda, ajan olmadan da vardırlar; paneli ya da uygulamayı kapatınca giderler. Bir satırın sözleri artık yoksa işareti de gider.

**Metnin solunda** sabitlediğin her satırın yanında bir raptiye, kendi isteklerinin yanında bir konuşma balonu durur. Satırı sabitlemek ya da sabitlemeyi kaldırmak için simgeye tıkla. Bir satıra gittiğinde o satır bir kez yanar, hangisi olduğunu görürsün.

**Seç ve kopyala:** metnin üzerinde sürükle, sonra `Ctrl+C`. Program fareyi kendi kullanıyorsa sürüklerken `Shift` tuşunu basılı tut.

**Ajana yazdığın mesajda yeni satır:** `Shift+Enter`.

Bütün tuşlar [klavye ve fare](keyboard-and-mouse.md) sayfasında.

## Sana ne haber verir

- O anda görmediğin terminaller için pencere içinde kısa iletiler. Tıklayınca oraya gider.
- Windows bildirimleri, yalnızca pencere önde değilken. Terminalin ya da kişinin adını söyler, içeriği asla.
- Weavr'ın Windows görev çubuğundaki simgesi. Pencere önde değilken hareket eden bir şerit bir ajanın çalıştığını, dolu sarı bir şerit bir ajanın seni beklediğini söyler. Bir sayı da işini bitiren, ama terminaline henüz bakmadığın kaç ajan olduğunu gösterir; dokuzdan fazlası `9+` olur. Mac'te Dock'taki simgede yalnızca sayı vardır.

Hangilerini istediğini **Ayarlar** → **Bildirimler** sayfasında seç.

## Ekiple çalışmak

| Bunu yapmak için | Tuş | Sayfa |
| --- | --- | --- |
| Terminal paylaş | `Ctrl+Shift+S` | [Paylaşım](sharing.md) |
| Soruları gör ve yanıtla | `Ctrl+Shift+Q` | [Sorular ve yanıtlar](questions.md) |
| Ekip arkadaşlarına yaz | `Ctrl+Shift+M` | [Ekip mesajları](team-messages.md) |

Ekip mesajları yalnızca uygulamadadır.

## Modlar ve temalar

Yalnızca uygulamada vardır: başkalarının yayımladığı ya da senin yazdığın paneller, komutlar ve bütün bir görünüm. Bkz. [modlar ve temalar](mods-and-themes.md).

## Pencereyi kapatmak

Pencereyi kapatmak hiçbir şeyi bitirmez. Terminallerin yerel servise aittir ve çalışmaya devam eder. Weavr'ı yeniden aç, hepsi orada.

Programları bitirmek için onları tek tek bitir ya da servisi durdur. Bu hepsini bitirir:

```sh
weavr daemon stop
```

## Uygulama ve terminal arayüzü birlikte

İkisi aynı terminalleri gösterir, ikisini aynı anda açık tutabilirsin. Bir terminalin boyutu ona bakan herkes için aynıdır; bu yüzden birinden ötekine geçince değişebilir.

## Sırada

- [Ayarlar](settings.md)
- [Modlar ve temalar](mods-and-themes.md)
