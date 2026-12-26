---
title: İlk on dakika
summary: Bir proje aç, terminalinin yanına bir ajan başlat, çık; dönünce hepsi hâlâ çalışıyor olsun.
order: 3
group: Başlangıç
---

# İlk on dakika

Weavr ([kur](install.md)) ve üçüncü adım için Claude Code, Codex ya da OpenCode gibi bir kodlama ajanı gerekir. Hesap gerekmez.

## 1. Projeni aç

Bir terminalde:

```sh
cd shop
weavr
```

Ya da masaüstü uygulamasında: Başlat menüsünden Weavr'ı aç, `Ctrl+Shift+O` tuşlarına bas ve klasörü seç.

Klasör artık bir çalışma alanı, içinde de bir terminal açık. Bu sıradan bir terminal: her zaman ne yazıyorsan onu yaz.

![Terminalde ilk açılış: solda çalışma alanı, bir terminal ve karşılama penceresi](../pictures/first-start-tr.png)

## 2. Bir komut bul

`F1` tuşuna bas. Bir liste açılır. İstediğin şeyden bir sözcük yaz, örneğin "böl", sonra Enter'a bas.

Tuş ezberlemen gerekmez: her komut, terminal ve ayar bu listededir. Terminalde sol üstteki **≡ Weavr** yazısına tıklayınca da açılır.

## 3. Terminalinin yanına bir ajan başlat

1. **Yeni terminal…** penceresini aç: uygulamada `Ctrl+Shift+N`, terminalde `Ctrl+B` ve ardından `C` (büyük C).
2. Ajanı seç. Weavr'ın bilgisayarında bulduğu ajanlar listededir.
3. Nerede açılacağını seç: yeni sekmede ya da açık terminalin sağında.
4. Enter'a bas.

Her zaman yaptığın gibi bir terminale `claude`, `codex` ya da kullandığın aracın adını da yazabilirsin. Weavr onu tanır.

Ajana bir iş ver. Soldaki satırında "çalışıyor" yazar; bir şey sorunca "seni bekliyor" olur.

## 4. Seni bekleyene git

İkinci bir sekme aç ve orada çalış. Ajan bitirince ya da bir şey sorunca bunu solda ve kısa bir iletide görürsün. Uygulamada `Ctrl+Shift+G`, terminalde `Ctrl+B` ve ardından `g` seni oraya götürür.

## 5. Çık ve geri dön

Uygulamanın penceresini kapat. Terminalde `Ctrl+B`, sonra `d` tuşuna bas.

Her şey çalışmaya devam eder. Weavr'ı yeniden aç ya da aynı klasörde `weavr` yaz: hepsi orada.

Nelerin çalıştığına dışarıdan da bakabilirsin:

```sh
weavr sessions
```

## 6. Bir ajana, işini bölmeden sor

`api` terminalindeki ajan projeyi biliyor. Ona herhangi bir terminalden sor:

```sh
weavr ask api "Bu servis hangi portu kullanıyor?"
```

Yanıt, yalnızca okuyan ayrı bir çalıştırmadan gelir. Ajanın kendi işi sürer. Bu, Claude Code, Antigravity ve OpenCode 2 ile çalışır; bkz. [ajanlar](coding-agents.md).

## Sırada

- [Çalışma alanları, sekmeler ve paneller](workspaces-tabs-panes.md)
- [Ajanlar](coding-agents.md)
- [Klavye ve fare](keyboard-and-mouse.md)
- [Ekiple çalış](teams.md)
