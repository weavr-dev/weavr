---
title: Ayarlar
summary: Masaüstü uygulamasının ve terminal arayüzünün her ayarı, ne yaptığı ve başlangıçtaki hâli.
order: 9
group: Kullanım
---

# Ayarlar

Uygulama ve terminal arayüzü kendi ayarlarını ayrı ayrı tutar. İkisini de kullanıyorsan ve bir şeyi, örneğin **Yeniden başlayınca kaldığı yerden sür** ayarını kapatmak istiyorsan ikisinde de kapat. Hesabın, paylaştıkların, uzaktan erişim ve kendiliğinden güncelleme her yerde aynıdır.

## Masaüstü uygulamasında

`Ctrl+,` ile açılır. Her değişiklik hemen geçerli olur.

![Uygulamanın ayarları, "Görünüm ve dil" sayfası açık](../pictures/settings-look-tr.png)

### Görünüm ve dil

| Ayar | Seçenekler | Başlangıçta |
| --- | --- | --- |
| **Renkler** | Windows gibi, Koyu, Açık | Windows gibi |
| **Dil** | Windows gibi, English, Türkçe | Windows gibi |
| **Terminallerdeki yazı boyutu** | 9 ile 28 arası | 13 |
| **Terminal listesi** | Açık, kapalı. Kapalıyken küçüktür | Açık |
| **Terminal listesi küçükken** | Simge, Yalnız yazı, Tamamen gizli | Simge |
| **Listede yalnız ajanlar** | Açık, kapalı. Diğer terminaller sekmelerdedir | Açık |
| **Listede yalnız başlıklar** | Açık, kapalı. Açıkken her terminale tek satır | Kapalı |
| **Arka plan işleri tek satırda** | Kaç işten fazlasında, 1 ile 20 arası, ya da Hiçbir zaman | 3'ten fazlasında |
| **F1 komut listesini açar** | Açık, kapalı | Açık |

Listenin ne gösterdiği ve küçükken ne yaptığı [masaüstü uygulaması](desktop-app.md) sayfasındadır. Bir [tema](mods-and-themes.md) kendi renklerini getirebilir.

### Terminaller

| Ayar | Ne yapar | Başlangıçta |
| --- | --- | --- |
| **Bir terminal kapanmadan önce** | **Hep sor** ya da boşta olanı **Hemen kapat**. Süren bir iş varsa Weavr her durumda sorar | Hemen kapat |
| **Yeniden başlayınca kaldığı yerden sür** | Ajanlar ve kabuklar her çalışma alanında kendiliğinden yeniden başlar. Hiçbir ajan kendiliğinden işe koyulmaz | Açık |
| **Yapıştırılan metni açık göster** | Claude Code'da yapıştırdığın 50 satıra kadar metin, kendin yazmışsın gibi mesajında durur. Kapalıyken Claude Code onu tek satıra katlar | Açık |

### Modlar ve temalar

Mod ve tema bul, kur, kapat. Bkz. [modlar ve temalar](mods-and-themes.md).

### Bildirimler

Windows bildirimleri yalnızca Weavr'ın penceresi önde değilken gelir. Terminalin ya da kişinin adını söyler; sorulanı ya da ekrandakini asla göstermez.

| Ayar | Başlangıçta |
| --- | --- |
| **Bir ajan seni bekliyor** | Açık |
| **Bir ekip arkadaşın soru sordu ya da yanıt geldi** | Açık |
| **Bir ajan işini bitirdi** | Kapalı |
| **Ajanların çalıştığını görev çubuğu simgesinde göster** | Açık |
| **Kaç ajanın bitirdiğini görev çubuğu simgesinde göster** | Açık |
| **Pencere içinde kısa iletiler** | Açık |
| **Weavr becerisini öner** | Açık |

Simgenin ne gösterdiği [masaüstü uygulaması](desktop-app.md) sayfasındadır. İki anahtarından ilki, seni bekleyen bir ajanın şeridi için de geçerlidir. Mac'te yalnızca ikincisi vardır: **Kaç ajanın bitirdiğini Dock simgesinde göster**.

### Klavye

Bakmak için bütün tuşlar. Henüz değiştirilemezler.

### Ekip

Hesabın, ekiplerin, davetler, üyeler ve paylaştıkların. Bkz. [ekipler](teams.md).

### Uzaktan erişim

Kendi terminallerin, kendi tarayıcında. Sen açana kadar kapalıdır. Bkz. [terminallerin tarayıcıda](browser.md).

**Bir ajan bitince telefonlarıma haber ver**, bu bilgisayarın [telefonuna bildirim](browser.md) gönderip gönderemeyeceğini belirler. Telefondaki uygulamada açmadan hiçbir şey gitmez.

### Güncellemeler

**Kendiliğinden güncelle**, **Güncellemeleri denetle** ve bir şey takılırsa **Weavr'ı yeniden başlat**. Bkz. [güncelle ve kaldır](update-and-uninstall.md).

**Günlük sayım** Weavr'ın [bu bilgisayarı sayıp sayamayacağını](what-the-server-sees.md) belirler, **Ne gönderilir** mesajların tam metnini gösterir. Sen evet demeden kapalıdır. Terminal arayüzünde aynı anahtar vardır: buradaki değişiklik orada da geçerlidir.

### Hakkında

Sürüm, lisans ve Weavr'ın parçalarının lisansları.

## Terminal arayüzünde

`Ctrl+B`, sonra `s` ile açılır.

| Bölüm | Ayar | Ne yapar | Başlangıçta |
| --- | --- | --- | --- |
| Görünüm ve tuşlar | **Renkler** | Otomatik, Terminalin renkleri, Weavr, Gece, Açık zemin, Yüksek karşıtlık | Otomatik |
| | **Dil** | Weavr'ın kendi metinlerinin dili. Komutlar aynı kalır | Bilgisayarın dili |
| | **Sol sütun** | Solda çalışma alanları ve terminaller | Görünür |
| | **F1 komut listesini açar** | Kapalıysa `F1` programa gider | Açık |
| Uyarılar | **Ses** | Bir ajan bitirince ya da seni bekleyince terminalinin zili | Açık |
| | **Ekrandaki mesajlar** | Görmediğin bir ajan için köşede bir satır | Açık |
| Ajanlar | **AI araçları ve Weavr becerisi…** | Weavr'ın bulduğu araçlar ve [beceri](coding-agents.md) | |
| | **Weavr becerisini öner** | Ajanda yoksa tek satırla sorar | Açık |
| Terminaller | **Yeniden başlayınca kaldığı yerden sür** | Uygulamadaki gibi | Açık |
| | **Kapatmadan önce hep sor** | Kapalıysa yalnızca süren bir iş varken | Kapalı |
| Ekip ve uzaktan erişim | **Ekip…**, **Uzaktan erişim…** | Hesabın, ekip arkadaşların, tarayıcın | |
| Weavr | **Kendiliğinden güncelle**, **Güncellemeleri denetle…** | Bkz. [güncelle ve kaldır](update-and-uninstall.md) | Açık |
| | **Günlük sayım**, **Ne gönderilir** | Weavr [bu bilgisayarı sayabilir mi](what-the-server-sees.md), ve mesajların tam metni | Kapalı |

Yazı tipi ve boyutu Weavr'da değil, terminal programında ayarlanır.

## Penceresiz

| Değişken | Ne yapar |
| --- | --- |
| `WEAVR_LANG` | `en` ya da `tr`: komutun ve terminal arayüzünün dili |
| `WEAVR_HOME` | Weavr'ın tuttuğu her şey için başka bir klasör. Kendi klasörü olan bir Weavr'ın kendi servisi ve kendi terminalleri olur |
| `WEAVR_NO_COUNT` | Değeri `1` ise, ne yanıt verilmiş olursa olsun [günlük sayım](what-the-server-sees.md) kapalı kalır, Weavr da sormaz. Yerel servis başlarken okunur |
| `NO_COLOR` | Terminal arayüzü renk kullanmaz |

## Sırada

- [Klavye ve fare](keyboard-and-mouse.md)
- [Weavr'ın tuttuğu dosyalar](files.md)
