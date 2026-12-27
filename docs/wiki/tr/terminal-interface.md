---
title: Terminal arayüzü
summary: Zaten kullandığın terminalin içinde Weavr. Nasıl açılır, içinde nasıl gezilir, çalışır bırakıp nasıl çıkılır; SSH ile de.
order: 11
group: Terminalde
---

# Terminal arayüzü

Bir proje klasöründe `weavr` yaz, Weavr terminalinin içinde açılır. Windows, Linux ve macOS'ta çalışır.

```sh
cd shop
weavr
```

![Terminal arayüzü: solda çalışma alanları, üstte sekmeler, iki panel, altta durum satırı](../pictures/terminal-interface-tr.png)

## İçinde gez

- **Fareyle:** bir panele, sekmeye ya da soldaki bir ada tıkla. `[≡]` panelin menüsünü açar, `[x]` paneli kapatır.
- **Komut listesiyle:** `F1`, sonra bir sözcük yaz.
- **Tuşlarla:** `Ctrl+B` tuşlarına bas, bırak, sonra bir tuşa bas. `?` hepsini gösterir. [Tuş tablosunda](keyboard-and-mouse.md) da vardır.

Yazdığın öteki her şey paneldeki programa gider.

## Çık ve geri dön

`Ctrl+B`, sonra `d`. Her şey çalışmaya devam eder. Dönmek için yeniden `weavr` yaz.

Bu, bir sunucuda da işe yarar: SSH bağlantısı aç, orada `weavr` başlat, bağlantı kopsun. Programlar sürer, bir sonraki girişinde `weavr` onları yeniden gösterir.

## Yalnızca tek terminali göster

```sh
weavr session attach api
```

Bu, tek bir terminali bütün pencerede gösterir. `Ctrl+B`, sonra `d` onu çalışır bırakıp çıkar.

## Weavr içinde Weavr

`weavr` kendi panellerinden birinde ikinci kez açılmaz. Onun yerine başka bir çalışma alanını soldaki listeden aç. İçerideki bir programa `Ctrl+B` gerekiyorsa `Ctrl+B` tuşlarına iki kez bas: ikincisi programa gider.

Bazı komutlar bir Weavr terminalinin içinde reddedilir, çünkü oradaki bir ajan onları senin adına kullanabilirdi: giriş yapmak, paylaşmak, davet etmek, soruyu kabul etmek, güncellemek. Bunları arayüzün kendisinde (`Ctrl+B`, sonra `S`, `t`, `q` ya da `s`), uygulamada ya da Weavr dışındaki bir terminalde yap. [Bütün komutlar](commands.md) sayfası onları işaretler.

## Kopyala ve yapıştır

- Kopyalamak için metnin üzerinde sürükle. Çift tık sözcüğü, üçlü tık satırı kopyalar.
- Kendi terminal programınla seçmek için sürüklerken `Shift` tuşunu basılı tut.
- Her zamanki gibi yapıştır. Bir kabuğa birkaç satır gidecekse Weavr önce sorar.

## Renkler

**Ayarlar** → **Renkler**. **Otomatik**, terminalinin arka planına uyar. Renkler yanlış görünüyorsa [sorun giderme](troubleshooting.md) sayfasına bak.

## Terminal arayüzünde olmayanlar

Ekip mesajları, modlar ve temalar, sabitlenmiş terminaller yalnızca [masaüstü uygulamasındadır](desktop-app.md).

## Sırada

- [Klavye ve fare](keyboard-and-mouse.md)
- [Bütün komutlar](commands.md)
