---
title: Sorun giderme
summary: Bir şey çalışmayınca ne yapılır - kurulum, ajanlar, renkler, tarayıcı, ekip.
order: 26
group: Güvenlik ve yardım
---

# Sorun giderme

Çoğu sorunda iki şey işe yarar. Birincisi Weavr'ı yeniden başlatmak: uygulamada **Ayarlar** → **Güncellemeler** → **Weavr'ı yeniden başlat**. Bir şey yapmadan önce neyin biteceğini gösterir.

İkincisi, sende hangi sürümün olduğunu ve Weavr'ın kendisi için ne dediğini bilmek. Sürüm uygulamada **Ayarlar** → **Hakkında** sayfasında yazar. Komutla:

```sh
weavr --version
weavr status
```

## Kurulum

### Windows uyarıyor ya da kurulumu engelliyor

Weavr henüz imzalı değil, bu yüzden Windows ve virüs tarayıcıları onu tanımaz. Satır engellendiyse [elle kur](install.md). Bilgisayar bir şirketinse onunla ilgilenen kişinin klasöre izin vermesi gerekebilir.

Bir tarayıcı dosyaya zararlı yazılım derse izin verme. [Önce sor](https://github.com/weavr-dev/weavr/issues); sürümü ve tarayıcının adını yaz.

### Kurduktan sonra "weavr" bulunamıyor

**Yeni** bir terminal aç: açık olan, yeni PATH'i henüz bilmez. Linux ve macOS'ta kurulumun sonunda yazana bak: `~/.local/bin` klasörünün nasıl ekleneceğini söyler. Mac'te satırın yeri `~/.zprofile` dosyasıdır, bkz. [kurulum](install.md).

### `weavr-core` bulunamadı ya da "Weavr servisi kurulu değil"

`weavr` ve `weavr-core` aynı klasörde olmalıdır. Weavr'ı yeniden kur. Çalışma alanların kalır.

### Eski sürümde kalıyor

Yeni sürüm, Weavr yeniden başladıktan sonra kullanılır. "Yerel servis bu uygulamadan eski" yazısı da aynı anlama gelir.

Neden bu değilse Weavr'a sor: uygulamada **Ayarlar** → **Güncellemeler** → **Güncellemeleri denetle** ya da Weavr dışındaki bir terminalde:

```sh
weavr update
```

Aşağıdaki üçü bunun yanıtlarıdır. Üçünde de hiçbir şey kurulmamıştır ve terminallerin sürer. Güncellemeler kendiliğinden geliyorsa Weavr bir saat içinde yeniden bakar. 1.0.14'ten eski bir uygulama yalnızca yanlarında yazan sözcüğü gösterir.

### "GitHub yeni sürüm için yanıt vermedi"

Eski uygulamada: `update_github_unreachable`. Weavr yeni bir sürümü ancak weavr.dev ile GitHub aynı dosyayı gösterince kurar; GitHub'a ise sorulamadı.

Çoğunlukla beklemek yeter. Ağın GitHub'ı sürekli engelliyorsa [elle kur](install.md).

### "weavr.dev yeni bir sürüm sunuyor ama GitHub'da henüz yok"

Eski uygulamada: `update_not_at_github`. İkisi henüz aynı yerde değil. Bir şey yapman gerekmez. Sonraki bakışı bekle.

### "weavr.dev ile GitHub yeni bir sürüm için farklı dosyalar gösteriyor"

Eski uygulamada: `update_sources_differ`. Uygulama, penceresi boyunca bir satırda **Güncelleme kurulmadı** yazar; terminal arayüzü en alt satırında **! Güncelleme kurulmadı** yazar, yazdığın `weavr` komutları da bunu kendi yanıtlarından önce söyler.

Bunu ciddiye al. Bizim bir hatamız olabilir. Biri iki yerden birinde dosyayı değiştirmiş de olabilir.

1. Bu açıklığa kavuşana kadar Weavr'ı elle kurma, kuran satırı da çalıştırma.
2. Bilinen bir durum mu diye [GitHub'daki issue'lara](https://github.com/weavr-dev/weavr/issues) bak.
3. Değilse orada bildir; saatini ve `weavr --version` çıktısını yaz.

Sonraki bir bakış sorun bulmayınca ileti kendiliğinden gider.

## Ajanlar

### Bir ajan listede yok

Windows'ta Weavr, yeni kurduğun ajanı listeyi yeniden açtığında bulur. macOS ve Linux'ta yeni klasörlere başlarken bakar: Weavr'ın penceresini kapat ve yeniden aç. Bu yetmezse Weavr'ı yukarıda anlatıldığı gibi yeniden başlat.

Hâlâ yok mu?

- Komutu sıradan bir terminalde çalışıyor mu? Çalışmıyorsa PATH'inde değildir.
- Uygulama Claude Code, Antigravity, OpenCode ve Codex'i sunar. Başkası için bir kabuk aç ve komutunu yaz.
- Weavr'da her zaman bir kabuk açıp ajanı orada başlatabilirsin. Weavr onu tanır.

### Bir ajanın durumu yanlış

Weavr durumu ajanın ekranından okur; ajanın aracı güncellenince o ekran değişebilir.

```sh
weavr agents explain api
```

Bu, Weavr'ın ne gördüğünü gösterir. Başkalarının görmemesi gerekenleri çıkardıktan sonra onu bir [bildirimle](https://github.com/weavr-dev/weavr/issues) gönder.

### "api terminalinde desteklenen bir ajan çalışmıyor"

`weavr ask`, o terminalde açık olan bir ajan ister. Açıksa [yanıtlayabilenlerden](coding-agents.md) biri mi, ona bak.

### Yeniden başlatınca "sürdürülemedi"

Ajan ancak hangi konuşmada olduğu kesinse kendiliğinden sürer. **Devam et…** düğmesine bas ve birini seç, ya da yenisi için **Yeniden başlat**. Codex, OpenCode ve Antigravity'de yalnız **Yeniden başlat** vardır: Weavr emin değilse eski konuşmayı aracın kendisinde sürdür. Bir cevaptan sonra dururken Weavr açıksa konuşma kesinleşir.

## Terminaller

### "Program 1 koduyla bitti"

Program kendisi bitti ve "bir şey ters gitti" dedi. Weavr yalnızca sayıyı gösterir. Üstündeki son satırlara bak: nedeni çoğunlukla orada yazar. Sonra **Yeniden başlat** düğmesine bas.

Son satırlar gittiyse arada servis yeniden başlamıştır. Ne dediğini görmek için programı bir kabukta başlat:

1. Aynı çalışma alanında bir kabuk aç.
2. Komutu orada yaz.

Kabuk böyle bir program olmadığını söylerse program PATH'inde değildir.

### Terminal arayüzünde renkler yanlış görünüyor

- **Ayarlar** → **Renkler** altında **Terminalin renkleri** seçeneğini seç. Bu her yerde çalışır.
- Terminalin bütün renkleri gösterebildiği hâlde Weavr az renk kullanıyorsa terminalin bunu söylemiyordur. `COLORTERM` değişkenini `truecolor` yap.
- Hiç renk yok mu? O zaman `NO_COLOR` değişkeni ayarlıdır.

### Boyutu değiştirince renkli satırlar sağ kenara kadar uzanıyor

Bu [bilinen bir hata](https://github.com/weavr-dev/weavr/issues/1). Program ekranını yeniden çizer çizmez geçer.

### Weavr yeniden başlayınca bir program kapandı

Windows'ta bir Weavr terminalinin **içinden** açtığın program servisle birlikte biter. Açık kalması gerekenleri Başlat menüsünden aç.

### Bir tuş programa ulaşmıyor

Terminal arayüzünde `F1` ve `Ctrl+B`, uygulamada `F1` ve `Ctrl+Shift` ile başlayan tuşlar Weavr'ındır. **F1 komut listesini açar** ayarını kapat ya da bir kez göndermek için `Ctrl+B` tuşlarına iki kez bas.

### "Bu terminal zaten Weavr'ın içinde"

`weavr` kendi içinde açılmaz. Soldan başka bir çalışma alanı seç.

## Uygulama

### "Weavr zaten açık, ama penceresi yanıt vermiyor"

Görev Yöneticisi'nde `weavr-app.exe` programını sonlandır ve Weavr'ı yeniden başlat. `weavr-core.exe` programına dokunma: terminallerin onda çalışır.

### "Weavr zaten yönetici olarak açık"

Penceresini görev çubuğunda ara ya da onu kapatıp Weavr'ı olağan biçimde başlat.

### "Weavr kendi klasörüne yazamıyor"

Disk dolu mu, [Weavr'ın klasörüne](files.md) yazabiliyor musun, ona bak.

## Hesap ve ekip

### "Yetki ve onay bir insandan gelir"

Komutu Weavr'ın içindeki bir terminalde verdin. Weavr dışındaki bir terminalde, uygulamada ya da terminal arayüzünde yap. Zaten öyle yaptıysan terminalin yönetici olarak çalışıyor olabilir: olağan bir terminal kullan.

### "Bu bilgisayarın girişi masaüstünün anahtarlığında ve o kilitli ya da yanıt vermiyor"

Bu, Linux'ta olur. Girişin kaybolmadı, terminallerin sürer. Anahtarlık açılınca Weavr kendiliğinden bağlanır.

- Anahtarlığın kilidini aç; örneğin masaüstünün parolalarını gösteren programında. Bilgisayar parolanı sormadan oturum açıyorsa anahtarlık genellikle kilitli kalır.
- Ya da yeniden `weavr login` yaz: masaüstün o zaman anahtarlığın parolasını sorabilir.
- Masaüstünde hiç anahtarlık yok ve Weavr yine de bunu mu söylüyor? O zaman [Weavr'ın klasöründeki](files.md) `in-keyring.json` dosyası bozulmuştur ve Weavr bir anahtarlıkta ne olduğunu artık bilmiyordur. O dosyayı sil ve yeniden giriş yap.
- Artık açamıyor musun? O zaman `weavr logout`, ardından `weavr login`. Bu bilgisayardan paylaştıkların bununla biter.

### Ekip çevrimdışı

Yerel iş sürer. Nedenini `weavr status` söyler, Weavr kendiliğinden yeniden dener. Şirket ağında bağlantı engellenmiş olabilir: Weavr'ın app.weavr.dev adresine HTTPS ve WebSocket ile ulaşması gerekir.

### Bir soru ajanıma ulaşmıyor

Nedenini sorunun kendisi söyler. Çoğunlukla

- ajan hâlâ çalışıyordur
- önce **sana** bir şey soruyordur
- yazı satırında gönderilmemiş metin vardır: gönder ya da sil
- orada bir menü açıktır: kapat

### Ekip arkadaşım terminalimi görmüyor

`weavr grants` çıktısına bak: paylaşım orada mı, bu kişi için ve bu ekipte mi, süresi dolmamış mı?

### "Weavr burada hangi bilgisayarların tanındığını okuyamıyor"

[Weavr'ın klasöründeki](files.md) `known-computers.json` dosyası bozuk, ya da onu başka bir program tutuyor. Mesajlar, Weavr dosyayı okuyabilene kadar bekler. Önce bilgisayarı yeniden başlat. Yetmezse:

1. Weavr'ı kapat ve yerel servisi `weavr daemon stop` ile durdur. **Bütün terminaller biter.**
2. Dosyaya başka bir ad ver, örneğin `known-computers.old`. Silme.
3. Weavr'ı yeniden başlat.

Weavr o zaman yeni bir listeye başlar. Herkesi ve bilgisayarlarını, ilk günkü gibi, sunucunun o anda söylediği gibi alır. Kodla karşılaştırdığın kişilerle [yeniden karşılaştırman](team-messages.md) gerekir.

## Tarayıcı bağlanmıyor

| Gördüğün | Ne yapmalı |
| --- | --- |
| Bilgisayarın listede yok | app.weavr.dev adresinde bilgisayardakiyle aynı hesapla giriş yap |
| Bilgisayar çevrimdışı | Kapalı, uykuda ya da bağlantısı yok. Orada `weavr status` çıktısına bak |
| Uzaktan erişim kapalı | Bilgisayarda aç. Bir tarayıcıyı kesmek de onu kapatır |
| Tarayıcı eşleşmemiş | Bilgisayarda yeni bir kod oluştur. 90 gün kullanılmayan tarayıcı unutulur; verilerini sildiğinde ya da orada çıkış yaptığında da |
| Kod çalışmıyor | Bir kez, beş dakika çalışır; beş yanlış denemeden sonra da çalışmaz. Yenisini oluştur |
| Tarayıcı çok eski | Güncelle: Chrome ya da Edge 133, Firefox 130, Safari 17 ya da daha yenisi |

## Hâlâ çözülmedi mi?

[GitHub'da bir issue](https://github.com/weavr-dev/weavr/issues) yaz; uygulama için [buraya](https://github.com/weavr-dev/weavr-app/issues). Şunlar işe yarar:

- sistemin
- şunun yazdığı:

  ```sh
  weavr --version --verbose
  ```

- ne yaptığın, ne beklediğin ve ne olduğu

Issue'lar herkese açıktır. Göndermeden önce metinlerde ve resimlerde ad, yol ve anahtar olup olmadığına bak. Güvenlik açığı için [özel bildirimi](https://github.com/weavr-dev/weavr/security) kullan.

## Sırada

- [Sık sorulanlar](faq.md)
