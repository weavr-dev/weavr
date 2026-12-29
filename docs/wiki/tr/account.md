---
title: Hesap ve giriş
summary: Hesap ne işe yarar, nasıl giriş ve çıkış yapılır, birkaç hesap nasıl kullanılır, bilgisayarların nasıl yönetilir.
order: 13
group: Birlikte
---

# Hesap ve giriş

Kendi terminallerin ve ajanların için hesap gerekmez. Hesap iki şey içindir:

- [ekiple çalışmak](teams.md)
- [terminallerin kendi tarayıcında](browser.md)

Giriş yapmak tek başına hiçbir şey paylaşmaz.

## Giriş yap

GitHub ile giriş yaparsın. Weavr GitHub parolanı asla sormaz.

- **Uygulama:** **Ayarlar** → **Ekip** → **GitHub ile giriş yap**.
- **Terminal arayüzü:** `Ctrl+B`, sonra `t`, sonra **GitHub ile bağlan**.
- **Komut**, Weavr dışındaki bir terminalde:

  ```sh
  weavr login
  ```

Weavr bir adres ve bir kod gösterir. Adresi tarayıcında aç, kodu yaz ve onayla. Bilgisayar artık hesabındadır; adını değiştirebilirsin.

![Uygulamanın Ekip sayfasında GitHub'a yazılacak kod](../pictures/login-code-tr.png)

Her şey bağlı mı? Uygulama bunu sol altta söyler: **Ekip, çevrimiçi**. Komutla:

```sh
weavr whoami
weavr status
```

**Linux'ta** masaüstünün GNOME'daki gibi bir anahtarlığı varsa giriş, bilgisayar yeniden başlasa da kalır. Anahtarlık genellikle masaüstünde oturum açınca açılır; Weavr onu bekler ([kilitli kalırsa](troubleshooting.md)). Anahtarlık yoksa, örneğin bir sunucuda, giriş yeniden başlatmaya kadar sürer: o zaman aynı komutla bir kez daha giriş yap. Terminallerin için giriş gerekmez.

Bağlantı koparsa yalnızca ekibe ulaşamazsın. Terminallerin etkilenmez.

## Çıkış yap

- **Uygulama:** **Ayarlar** → **Ekip** → **Çıkış yap**.
- **Komut**, Weavr dışındaki bir terminalde:

  ```sh
  weavr logout
  ```

Bu bilgisayar hesaptan çıkar. Buradan paylaştığın her şey biter; eşleştirdiğin tarayıcılarla birlikte uzaktan erişim de. Terminallerin sürer.

Bu bilgisayarda başka hesaplar da duruyorsa onlar kalır. `weavr logout --all` hepsinden çıkar.

## Bir bilgisayarda birkaç hesap

İki GitHub hesabı mı kullanıyorsun? İkisi de bu bilgisayarda durabilir, toplam en çok beş hesap. Bunlardan biri etkindir. Birinden ötekine GitHub'a uğramadan ve kod yazmadan geçersin.

1. **İkincisini ekle**, bir kez. Uygulama: **Ayarlar** → **Ekip** → **Başka bir hesap ekle…**. Terminal arayüzü: `Ctrl+B`, sonra `t`, sonra aynı sözcükler. Girişi onayla. Artık yeni hesap etkindir, ilki de durur.
2. İstediğin zaman **geç**:
   - **Uygulama:** **Ayarlar** → **Ekip**, sonra hesabın yanındaki **Geç**.
   - **Terminal arayüzü:** `Ctrl+B`, sonra `t`, sonra **@deniz olarak sürdür**.
   - **Komut**, Weavr dışındaki bir terminalde:

     ```sh
     weavr accounts
     weavr account use deniz
     ```

Başka bir hesap etkinken bilgisayarın, ilk hesabın ekip arkadaşları için çevrimdışıdır:

| Sen dönene kadar bekler | Sürer | Biter |
| --- | --- | --- |
| Paylaştıkların; süreleri işlemeye devam eder | Terminaller ve ajanlar | Canlı paylaştığın terminal |
| Açık sorular ve mesajlar | Çalışma alanları ve ayarlar | Tarayıcının bağlantısı |

Uzaktan erişim her geçişte kapanır ve kendiliğinden açılmaz. Eşleştirdiğin tarayıcılar unutulmaz; yeniden açman yeter.

Bir tarayıcı bağlıysa ya da bir terminal canlı paylaşılıyorsa Weavr bunu bitirmeden önce sorar. Sunucu bu bilgisayarı bir hesap için artık kabul etmiyorsa, örneğin onu orada çıkardıysan, Weavr seni girişe götürür.

Bir hesabı bu bilgisayardan kaldırmak için **@deniz hesabını bu bilgisayardan çıkar…** seç; uygulamada bu, yanındaki ✕ düğmesidir. Onunla buradan paylaştıkların biter. Hesabın kendisi kalır.

GitHub, girişi tarayıcında hangi hesap açıksa onunla onaylar. O yanlış hesapsa önce github.com'a git, resmine, sonra "Switch account" ve "Add account" seçeneklerine bas. Ya da sayfayı gizli pencerede aç.

Bilgisayarı başka biri mi devralıyor? O zaman hesap değiştirme, `weavr logout --all` ile hepsinden çık: bu bilgisayarı kullanan herkes burada duran her hesapla sürdürebilir.

## Bilgisayarların

Giriş yaptığın her bilgisayar hesabında durur. Onları tarayıcında app.weavr.dev adresinde bulursun. Komutla:

```sh
weavr devices
weavr devices rename office office-pc
weavr devices remove old-laptop
```

Kaybettiğin ya da artık kullanmadığın bilgisayarı çıkar. Bağlantısı hemen kesilir, oradan paylaşılanlar biter. Bunu tarayıcında ya da bilgisayarlarının herhangi birinden yapabilirsin.

## Sırada

- [Ekipler](teams.md)
- [Sunucu ne görür](what-the-server-sees.md)
