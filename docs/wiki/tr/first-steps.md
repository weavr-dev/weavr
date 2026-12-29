---
title: İlk on dakika
summary: Uygulamayı ve projeni aç, terminalinin yanına bir ajan başlat, çık; dönünce hepsi hâlâ çalışıyor olsun.
order: 3
group: Başlangıç
---

# İlk on dakika

Weavr ([kur](install.md)) ve üçüncü adım için Claude Code, Codex ya da OpenCode gibi bir kodlama ajanı gerekir. Hesap gerekmez.

Bunlar Windows ve macOS uygulamasındaki adımlar. Linux için henüz uygulama yok: orada ya da terminali yeğliyorsan bu sayfanın sonundaki "Aynısı terminalde" başlığından devam et.

## 1. Projeni aç

Başlat menüsünden Weavr'ı aç. İlk açılışta bir klasör ister: **Gözat…** düğmesine bas ve projenin klasörünü seç.

Klasör artık bir çalışma alanı. **Bir şey başlat** altında **Komut satırı (kabuk)** satırına tıkla, o klasörde bir terminal açılır. Bu sıradan bir terminal: her zaman ne yazıyorsan onu yaz.

Sonra başka bir proje mi açacaksın? **Çalışma alanı aç…** soldaki listenin altında durur; tuşu `Ctrl+Shift+O`.

## 2. Bir komut bul

Sol üstteki **Ara ya da komut çalıştır** kutusuna tıkla ya da `F1` tuşuna bas. Bir liste açılır. İstediğin şeyden bir sözcük yaz, örneğin "böl", sonra Enter'a bas.

Tuş ezberlemen gerekmez: her komut, terminal ve ayar bu listededir.

## 3. Terminalinin yanına bir ajan başlat

1. Sekmelerin solundaki **+** düğmesine tıkla ya da `Ctrl+Shift+N` tuşlarına bas.
2. **Nereye** yazısının yanında **Sağa** seç. Ajan o zaman yeni bir sekmede değil, açık terminalin sağında açılır.
3. Ajana tıkla, başlar. Weavr'ın bilgisayarında bulduğu ajanlar listededir.

![Yeni terminal penceresi: seçilecek bir kabuk ve dört ajan, bir de nerede açılacağı](../pictures/new-terminal-tr.png)

Her zaman yaptığın gibi bir terminale `claude`, `codex` ya da kullandığın aracın adını da yazabilirsin. Weavr onu tanır.

Ajana bir iş ver. Soldaki satırında "çalışıyor" yazar; bir şey sorunca "seni bekliyor" olur.

## 4. Seni bekleyene git

İkinci bir sekme aç ve orada çalış. Ajan bitirince ya da bir şey sorunca bunu solda ve kısa bir iletide görürsün. İkisinden birine tıkla ya da `Ctrl+Shift+G` tuşlarına bas, oradasın.

## 5. Çık ve geri dön

Pencereyi kapat. Her şey çalışmaya devam eder. Başlat menüsünden Weavr'ı yeniden aç, hepsi orada.

## 6. Bir ajana, işini bölmeden sor

Diyelim ki adı `api` olan terminaldeki ajan projeyi biliyor; ad, soldaki satırında yazandır. Ona başka herhangi bir terminalden sor, örneğin kabukla açtığın yeni bir sekmeden (`Ctrl+Shift+T`):

```sh
weavr ask api "Bu servis hangi portu kullanıyor?"
```

Yanıt, yalnızca okuyan ayrı bir çalıştırmadan gelir. Ajanın kendi işi sürer. Bu, Claude Code, Antigravity ve OpenCode 2 ile çalışır; bkz. [ajanlar](coding-agents.md).

## Aynısı terminalde

Linux'ta yol budur, Windows'ta ve macOS'ta da çalışır. Projenin klasöründe:

```sh
cd shop
weavr
```

Klasör artık bir çalışma alanı, içinde de bir terminal hazır açık.

![Terminalde ilk açılış: solda çalışma alanı, bir terminal ve karşılama penceresi](../pictures/first-start-tr.png)

| Bunu yapmak için | Terminalde |
| --- | --- |
| Bir komut bul | `F1` ya da sol üstteki **≡ Weavr** yazısına tıkla |
| Ajan başlat | `Ctrl+B`, sonra `C` (büyük C). Ajanı ve nerede açılacağını seç, Enter'a bas |
| Seni bekleyene git | `Ctrl+B`, sonra `g` |
| Çık; her şey çalışmaya devam eder | `Ctrl+B`, sonra `d` |
| Geri dön | Aynı klasörde `weavr` yaz |

Bir ajana altıncı adımdaki komutla sorarsın. Nelerin çalıştığına dışarıdan da bakabilirsin:

```sh
weavr sessions
```

Daha fazlası [terminal arayüzü](terminal-interface.md) sayfasında.

## Sırada

- [Masaüstü uygulaması](desktop-app.md)
- [Çalışma alanları, sekmeler ve paneller](workspaces-tabs-panes.md)
- [Ajanlar](coding-agents.md)
- [Klavye ve fare](keyboard-and-mouse.md)
- [Ekiple çalış](teams.md)
