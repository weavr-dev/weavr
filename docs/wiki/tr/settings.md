---
title: Ayarlar
summary: Masaüstü uygulamasının ve terminal arayüzünün her ayarı, ne yaptığı ve başlangıçtaki hâli.
order: 9
group: Kullanım
---

# Ayarlar

Uygulama ve terminal arayüzü kendi ayarlarını ayrı ayrı tutar. İkisini de kullanıyorsan ve bir şeyi, örneğin **Yeniden başlayınca kaldığı yerden sür** ayarını kapatmak istiyorsan ikisinde de kapat. Hesabın, paylaştıkların, uzaktan erişim ve kendiliğinden güncelleme her yerde aynıdır.

## Masaüstü uygulamasında

`Ctrl+,` ile açılır. Terminallerinin durduğu yerde açılır, onlar bu sırada sürer; `Esc` ya da **Terminallere dön** geri götürür. Her değişiklik hemen geçerli olur.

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
| **Konuşma geçmişi çubuğu** | Claude Code ve Codex hep sağda mesajlarının durduğu çubukla açılır, tam ekran moduyla açılmaz. Bu yalnızca Weavr'da geçerlidir: kendi ayarları olduğu gibi kalır. Kabukta kendin yazdığın `codex`, senin ayarınla açılır. Açık terminallere, yeniden açılınca gelir | Açık |
| **Çubuk kapalıysa söyle** | Claude Code yine de bütün ekranı kaplarsa terminalin başlığında yazar. Tıklayınca bu ayarlara gelirsin | Açık |
| **Bir terminal kapanmadan önce** | **Hep sor** ya da boşta olanı **Hemen kapat**. Süren bir iş varsa Weavr her durumda sorar | Hemen kapat |
| **Yeniden başlayınca kaldığı yerden sür** | Ajanlar ve kabuklar her çalışma alanında kendiliğinden yeniden başlar. Hiçbir ajan kendiliğinden işe koyulmaz | Açık |
| **Yapıştırılan metni açık göster** | Claude Code'da yapıştırdığın 50 satıra kadar metin, kendin yazmışsın gibi mesajında durur. Kapalıyken Claude Code onu tek satıra katlar | Açık |
| **Oturum açınca Weavr'ın servisi başlasın** | Bilgisayarda oturum açar açmaz yerel servis penceresiz başlar. [Uzaktan erişim](browser.md) açıksa sen Weavr'ı açmadan da çalışır | Kapalı |
| **Pencere de açılsın** | Uygulama da açılır. **Yeniden başlayınca kaldığı yerden sür** açıksa terminallerin de kendiliğinden sürer | Kapalı |

Son ikisi için:

- Önceki terminaller pencere açılana kadar bekler. Yalnızca servis başladıysa bir tarayıcıdan çalışma alanlarına ulaşır, orada yeni terminal açabilirsin.
- Windows'ta ya da Mac'te **oturum açmadan hiçbir şey başlamaz**. Elektrik kesintisinden sonra bilgisayarın yeniden açılması ve senin oturum açman gerekir.
- Kapatmak için ilk anahtarı kapat: ikincisi de onunla kapanır. Çalışan hiçbir şey bundan dolayı bitmez.
- Weavr'ı Windows ayarlarından kapattıysan iki anahtar da kımıldamaz; bir düğme, yeniden izin verebileceğin yere götürür. Mac, Oturum Açma Öğeleri'ni Weavr'a söylemez: oraya kendin bak.
- Kendi derlediğin ya da başka bir klasörden çalışan bir Weavr kendiliğinden başlayamaz.

### Kullanım

Hesaplarının ne kadarını kullandığın ve her limitin ne zaman yenileneceği. Weavr bunu ajanın kendi programına sorar, giriş bilgilerini okumaz; değerler bu bilgisayarda kalır. Codex ve Antigravity söylüyor; Claude Code da, Weavr'ın açtığı bir terminalde ilk cevabından sonra. Kendi durum satırın varsa söylemez. Söylemeyen araç da bununla birlikte yazılır.

| Ayar | Seçenekler | Başlangıçta |
| --- | --- | --- |
| **Listenin altında göster** | Açık, kapalı. Araç başına bir çubuk: en dolu limiti, %80'den sonra uyarı renginde | Açık |
| **Kendiliğinden sor** | Açık, kapalı. Pencere öndeyken 15 dakikada bir, Weavr'da çalışan ajanlar için | Açık |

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

**Okuduğumu bildir**, mesajı yazanın senin okuduğunu öğrenip öğrenmeyeceğini belirler. Başta açıktır. Kapalıyken başkalarının okuduğunu sen de görmezsin. Bkz. [ekip mesajları](team-messages.md).

### Uzaktan erişim

Kendi terminallerin, kendi tarayıcında. Sen açana kadar kapalıdır. Bkz. [terminallerin tarayıcıda](browser.md).

**Bir ajan bitince telefonlarıma haber ver**, bu bilgisayarın [telefonuna bildirim](browser.md) gönderip gönderemeyeceğini belirler. Telefondaki uygulamada açmadan hiçbir şey gitmez.

### Güncellemeler

**Kendiliğinden güncelle**, **Güncellemeleri denetle** ve bir şey takılırsa **Weavr'ı yeniden başlat**. Bkz. [güncelle ve kaldır](update-and-uninstall.md).

**Günlük sayım** Weavr'ın [bu bilgisayarı sayıp sayamayacağını](what-the-server-sees.md) belirler, **Ne gönderilir** mesajların tam metnini gösterir. Sen evet demeden kapalıdır. Terminal arayüzünde aynı anahtar vardır: buradaki değişiklik orada da geçerlidir.

### Deneysel

Buradakiler henüz bitmedi. Kapatınca her şey eskisi gibi olur.

| Ayar | Seçenekler | Başlangıçta |
| --- | --- | --- |
| **Sohbet görünümü** | Açık, kapalı. Açıkken bir ajana sağ tıklayınca CLI ve GUI çıkar, bak: [Sohbet olarak ajan](coding-agents.md) | Kapalı |

### Hakkında

Sürüm, lisans, Weavr'ın parçalarının lisansları ve **GitHub'da yıldız ver**. Weavr yıldızı bir kez, terminallerin üstündeki bir satırda ister; hiçbir şey buna bağlı değildir.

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
| `CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN` | Claude Code'un bir değişkeni. Kendin ayarladıysan Claude Code için **Konuşma geçmişi çubuğu** değil, o geçerlidir. Değeri `0` ise Claude Code bütün ekranı kaplayabilir. Yerel servis başlarken okunur |
| `NO_COLOR` | Terminal arayüzü renk kullanmaz |

## Sırada

- [Klavye ve fare](keyboard-and-mouse.md)
- [Weavr'ın tuttuğu dosyalar](files.md)
