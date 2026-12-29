---
title: Weavr nedir
summary: Terminallerini ve kodlama ajanlarını çalışır tutan, hangisinin seni beklediğini gösteren bir Windows ve Mac uygulaması. Linux'ta terminalde çalışır.
order: 1
group: Başlangıç
---

# Weavr nedir

Weavr, kodlama ajanlarının çalıştığı terminaller için bir uygulamadır. Pencereyi kapatırsın, onlar sürer. Yeniden açınca hangisinin çalıştığını, hangisinin seni beklediğini görürsün. İzin verirsen bir ekip arkadaşın ajanlarından birine soru da sorabilir.

Windows için, önizleme olarak da macOS için yapılır. Linux için henüz uygulama yok: orada Weavr, yine önizleme olarak, [terminalde](terminal-interface.md) çalışır.

Hepsini kendi bilgisayarında hesapsız kullanabilirsin.

## Senin için ne yapar

- **Pencere kapanınca hiçbir şey kaybolmaz.** Terminallerin arka plandaki küçük bir programa, yerel servise aittir. Pencereyi kapat, yarın yeniden aç: hepsi yerinde.
- **Kimin seni beklediğini görürsün.** Weavr yaygın kodlama ajanlarını tanır; her birinin çalıştığını, bitirdiğini ya da senden yanıt beklediğini gösterir.
- **Projelerin düzenli durur.** Her proje klasörü, kendi sekmeleri ve panelleri olan bir çalışma alanıdır.
- **Yeniden başlatınca sürer.** Ajanlar ve kabuklar kendi yerlerinde kendiliğinden yeniden başlar.
- **Ekip izinle çalışır.** Ekip arkadaşın yalnızca paylaştığını görür ya da ona soru sorar, senin verdiğin süre boyunca. İstediğin an geri alırsın.
- **Terminallerine başka yerden de ulaşırsın.** Onları kendi tarayıcında, örneğin telefonunda açabilirsin. Sen açana kadar kapalıdır.

![Tek projeyle Weavr: solda çalışma alanları ve terminaller, yan yana iki ajan, biri yanıt bekliyor](../pictures/one-project-tr.png)

## Parçaları

| Parça | Nedir |
| --- | --- |
| Masaüstü uygulaması | Windows ve macOS için kendi penceresi olan program. Bkz. [masaüstü uygulaması](desktop-app.md) |
| app.weavr.dev | Hesabın varsa kendi tarayıcının bilgisayarlarını bulduğu sayfa. Bkz. [terminallerin tarayıcıda](browser.md) |
| `weavr` komutu | Weavr'ı Windows, Linux ve macOS'ta zaten kullandığın terminalin içinde açar, her iş için de ayrı bir komutu vardır. Uygulamayla birlikte gelir. Bkz. [terminal arayüzü](terminal-interface.md) ve [bütün komutlar](commands.md) |
| Yerel servis | Hiçbir pencere açık değilken terminallerini çalışır tutar. Kendiliğinden başlar; programının adı `weavr-core` |

Uygulama ve komut aynı çalışma alanlarını, aynı terminalleri gösterir. İkisini birden kullanabilirsin.

## Ne değildir

- Bir ajan değildir, ajan da getirmez. Claude Code, Codex ya da başka bir aracı sen kurarsın; o araç oradaki kendi hesabını kullanır.
- İşini bir sunucuda çalıştırmaz. Programlar senin bilgisayarında çalışır.

## Henüz olmayanlar

Weavr daha yolun başında, bazı yerleri hâlâ değişiyor. Şunlar bugün yok:

- ekip arkadaşının terminaline yazmak; izin verirse [canlı izleyebilirsin](sharing.md)
- ekip arkadaşının ajanına iş vermek; ona soru sorabilirsin
- ekip arkadaşının sorusunu telefondan yanıtlamak
- Linux için masaüstü uygulaması, telefon uygulamaları

## Sırada

- [Weavr'ı kur](install.md)
- [İlk on dakika](first-steps.md)
