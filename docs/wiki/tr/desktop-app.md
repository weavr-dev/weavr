---
title: Masaüstü uygulaması
summary: Windows uygulamasına bir tur. Soldaki liste, sekmeler ve paneller, bildirimler ve pencereyi kapatınca süren işler.
order: 9
group: Kullanım
---

# Masaüstü uygulaması

Uygulama Windows 10 ve 11 içindir ve erken bir sürümdür. `weavr` komutuyla aynı çalışma alanlarını, aynı terminalleri gösterir. Nasıl kurulacağı [Weavr'ı kur](install.md) sayfasında.

![Bölümleri numaralanmış pencerenin tamamı](../pictures/parts-of-the-window-tr.png)

## Pencerenin bölümleri

- **Soldaki listede** bütün çalışma alanları ve terminalleri, en üstte de sabitlenmiş terminaller durur. Her ajanın ne yaptığını bir işaret ve bir sözcük söyler. Ekip arkadaşlarının seninle paylaştıkları altta durur.
- **Sekmeler** panellerin üstündedir. `Ctrl+1` ile `Ctrl+9` arası onlara götürür.
- **Paneller** terminalleri gösterir. Panelin başlığında terminalin adı ve bir menü vardır.
- Sol üstteki **Ara ya da komut çalıştır**, `F1` gibi komut listesini açar.

## Komut listesi

`F1` ya da `Ctrl+Shift+P`. Bir adın parçasını yaz: komut, terminal, çalışma alanı ya da sekme. Enter oraya gider ya da onu yapar. Komutun tuşu yanında yazar.

Sözcüğü tam bilmen gerekmez. "zoom" bir paneli tek göstermeyi, "öldür" programı bitirmeyi bulur.

## Terminallerle çalış

Listedeki ya da panelindeki terminale sağ tıklayınca onunla yapabileceğin her şeyin olduğu menü açılır: yeniden adlandır, ne için olduğunu yaz, sabitle, paylaş, metin bul, arka plana al, kapat.

**Bul:** `Ctrl+Shift+F` terminalin yazdıklarında arar, yukarıda kalanlarda da.

**Seç ve kopyala:** metnin üzerinde sürükle, sonra `Ctrl+C`. Program fareyi kendi kullanıyorsa sürüklerken `Shift` tuşunu basılı tut.

**Ajana yazdığın mesajda yeni satır:** `Shift+Enter`.

Bütün tuşlar [klavye ve fare](keyboard-and-mouse.md) sayfasında.

## Sana ne haber verir

- O anda görmediğin terminaller için pencere içinde kısa iletiler. Tıklayınca oraya gider.
- Windows bildirimleri, yalnızca pencere önde değilken. Terminalin ya da kişinin adını söyler, içeriği asla.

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
