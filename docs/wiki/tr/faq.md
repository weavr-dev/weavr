---
title: Sık sorulanlar
summary: Ücret, hesap, gizlilik, ajanlar, sistemler ve modlar üzerine kısa yanıtlar.
order: 27
group: Güvenlik ve yardım
---

# Sık sorulanlar

## Başlamadan önce

### Ücreti ne?

Weavr, Apache License 2.0 altında ücretsiz ve açık kaynaklıdır. AI araçlarının ücretini yapanlar belirler; Weavr üstüne bir şey eklemez, pay almaz.

### Hesap gerekir mi?

Hayır. Hesap yalnızca ekiple çalışmak ve terminallerini tarayıcıda açmak içindir. Bkz. [hesap](account.md).

### Hangi sistemlerde çalışır?

Masaüstü uygulaması: Windows 10 ve 11, önizleme olarak macOS. Komut: aynıları, önizleme olarak da henüz uygulaması olmayan Linux. Bkz. [kurulum](install.md).

### Uygulama komuttan daha mı iyi?

Aynı terminalleri gösterirler. Windows'ta uygulamayla başla: onda mesajlar, modlar, temalar ve Windows bildirimleri vardır. Komut SSH ile ve her terminalde de çalışır. İstersen ikisini de kullan.

### Windows neden uyarıyor?

Çünkü programlar henüz imzalı değil. Kurulum her indirmeyi SHA-256 özetiyle doğrular. Bkz. [Windows uyarırsa ve indirdiğin dosyanın bizden olduğunu nasıl anlarsın](install.md).

### Weavr hesapsızken internete bağlanır mı?

Günde bir kez weavr.dev'e yeni sürüm olup olmadığını sorar, GitHub'a da yalnızca varsa. Bu istekler seninle, terminallerinle ya da projelerinle ilgili hiçbir şey söylemez. `weavr update --off` onları kapatır; Weavr'ı [onlar olmadan da kurabilirsin](install.md). Yalnızca günlük sayıma evet dediysen Weavr günde bir kez app.weavr.dev'e sürümünü, sistemini ve galeriden açık olan modları da bildirir. Uygulama galeriyi sen açınca alır. Listenin tamamı [sunucu ne görür](what-the-server-sees.md) sayfasındadır.

## Terminaller

### Pencereyi kapatınca programlarım biter mi?

Hayır. Yerel serviste çalışırlar. Onları sen bitirince, Weavr'ı ya da bilgisayarı yeniden başlatınca ya da `weavr daemon stop` ile biterler.

### Bilgisayarı yeniden başlatınca ne geri gelir?

Çalışma alanları, sekmeler, paneller, kabuklar ve ajanlar. Claude Code, Codex, OpenCode ve Antigravity konuşmasına devam eder; başka bir ajan, düğmesine bastığında yeni bir konuşmayla başlar. Kabukta çalışan bir komut yeniden başlatılmaz.

### Weavr bilgisayarla birlikte başlar mı?

Kendiliğinden başlamaz. Windows ve macOS uygulamasında **Ayarlar** → **Terminaller** altından açabilirsin: yalnızca yerel servis ya da pencereyle birlikte. İkisi de sen bilgisayarda oturum açınca başlar, elektrik kesintisinden sonra da böyledir. Bkz. [ayarlar](settings.md).

### Başka bir kabuk kullanabilir miyim?

Evet. Seçmezsen Weavr, Windows'ta Komut İstemi'ni, öteki sistemlerde alıştığın kabuğu açar. Başka birinin adını ver:

```sh
weavr session start --name ps -- powershell
```

### Yazıyı nasıl büyütürüm?

Uygulamada: `Ctrl` ile `+` ya da `-`, `Ctrl` ve fare tekerleği, ya da ayarlardaki **Terminallerdeki yazı boyutu**. Terminal arayüzünde bunu kendi terminal programın belirler.

### Tuşları değiştirebilir miyim?

Henüz değil. `F1` tuşunu programlara geri verebilirsin: **F1 komut listesini açar** ayarını kapat.

## Ajanlar

### Weavr ajan getirir mi?

Hayır. Kurduğun ajanlarla, oradaki hesabın ve ayarlarınla çalışır.

### Ajanımın yazdıklarını okur mu?

Ajanın çalıştığını mı beklediğini mi bilmek için ekranını bilgisayarında okur. Bu, bilgisayarından çıkmaz.

### `weavr ask` ücretli mi?

Ajan yanıtlamak için, her soruda olduğu gibi, modelini kullanır. Bu, sağlayıcısındaki hesabına yazılır. Bir ekip arkadaşın ajanına sorarsa **senin** hesabın kullanılır.

### Ajanlar bana sormadan birbirine sorabilir mi?

Kendi bilgisayarında evet, [beceriyle](coding-agents.md): yanıt, yalnızca okuyan bir çalıştırmadan gelir. Bir soruyu yanıtlayan ajan başkasına soramaz. Ekip arkadaşının ajanı yalnızca sahibi terminali paylaştıysa ve, başka türlü seçmediyse, evet derse yanıtlar.

## Ekip ve güvenlik

### Ekip arkadaşlarım ne görebilir?

Yalnızca paylaştığını. Başta bu hiçbir şeydir. Bkz. [paylaşım](sharing.md).

### Bir ekip arkadaşım ekranımı izleyebilir ya da terminalime yazabilir mi?

İzleyebilir, sen izin verirsen: tek kişi, tek terminal, en çok bir saat, kendin ilettiğin bir kodla. Orada olduğunu kırmızı bir işaret gösterir; istediğin an bitirirsin. Nasıl olduğunu ve neyi göze aldığını [paylaşım](sharing.md) sayfası anlatır.

Yazamaz. Bu bugün yok.

### Weavr'ın sunucusuna girilirse biri terminallerime ulaşabilir mi?

Uzaktan erişim kapalıysa bir ekip arkadaşınla canlı paylaştığın terminal dışında, o da paylaştığın sürece, sunucunun bir tarayıcıyı terminallerine ulaştıracak yolu yoktur; içlerinde yazanlar da sunucuda değildir. Uzaktan erişim açıksa ve eşleşmiş bir tarayıcın açıksa, ele geçirilmiş bir sunucu o sayfayı kötüye kullanabilir. Ajanlarına gelen soruları da okuyabilir ya da uydurabilir. Tamamı [sunucu ne görür](what-the-server-sees.md) sayfasında.

### Ekip arkadaşlarımın sorularını telefonumdan yanıtlayabilir miyim?

Bugün hayır. Tarayıcıda sorular değil, kendi terminallerin vardır.

### Sunucuyu kendim çalıştırabilir miyim?

Programı açık değil, bu yüzden hayır. Hesapsız kullanımda ona ihtiyacın yok.

## Modlar

### Bir mod güvenli midir?

Yalnızca kabul ettiğini yapabilir ve terminallerini asla okuyamaz. Program başlatabilen bir mod senin yapabildiğin her şeyi yapabilir; bu yüzden kimin yazdığına bak. Bkz. [modlar ve temalar](mods-and-themes.md).

### Modlar terminal arayüzünde çalışır mı?

Hayır, yalnızca masaüstü uygulamasında.

### Modumu galeriye nasıl koyarım?

Kökünde `mod.json` olan herkese açık bir depo ve `weavr-mod` konu etiketi. Bkz. [yayımla](publish.md).

## Sırada

- [Sorun giderme](troubleshooting.md)
- [Sözcükler](words.md)
