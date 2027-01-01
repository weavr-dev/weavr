---
title: Bütün komutlar
summary: Her weavr komutu bir örnekle, seçenekleri ve betikler için çıkış kodları.
order: 12
group: Terminalde
---

# Bütün komutlar

Yalın `weavr`, bulunduğun klasörde [terminal arayüzünü](terminal-interface.md) açar. Her komut kendini anlatır:

```sh
weavr --help
weavr grant --help
```

Örneklerde `api`, `web` ve `tests` terminal adlarıdır. `@deniz` ve `@elif` ekip arkadaşlarıdır.

**◆ işaretli komutlar** yalnızca Weavr dışındaki bir terminalde çalışır. İçeride bir ajan onları senin adına verebilirdi, bu yüzden orada reddedilirler. Uygulama ve terminal arayüzü aynı işleri sunar.

Birçok komut, betikler için `--json` alır.

## Terminaller ve çalışma alanları

| Komut | Ne yapar | Örnek |
| --- | --- | --- |
| `weavr sessions` | Terminalleri listeler: ad, durum, klasör ve kimlik | `weavr sessions --json` |
| `weavr session start` | Yeni bir terminalde program başlatır; program yazmazsan kabuğun açılır | `weavr session start --name web -- npm run dev` |
| `weavr session attach` | Tek bir terminali bu pencerede gösterir | `weavr session attach web` |
| `weavr session rename` | Terminale yeni bir ad verir | `weavr session rename web shop-web` |
| `weavr session describe` ◆ | Ne için olduğunu tek satırda yazar; `--clear` satırı siler | `weavr session describe web "Mağazanın ön yüzü"` |
| `weavr session terminate` | Programı bitirir; `--yes` eklemezsen önce sorar | `weavr session terminate web` |
| `weavr workspace open` | Bir klasörü arayüzde açar | `weavr workspace open shop` |
| `weavr workspace list` | Çalışma alanlarını listeler, son kullanılan başta | `weavr workspace list` |

`weavr session start` klasör için `--cwd` de alır. `--` işaretinden sonra gelen, programın kendisi ve kendi seçenekleridir.

Adda boşluk, `@` ve `/` olmaz; ad bir kimliğe (`ses_…`) de benzemez. İki terminalin adı aynıysa `weavr sessions` çıktısındaki kimliği kullan.

## Ajanlar

| Komut | Ne yapar | Örnek |
| --- | --- | --- |
| `weavr agents` | Ajanları ve seni bekleyen olup olmadığını listeler | `weavr agents` |
| `weavr agents start` | Ajan başlatır, istersen ilk göreviyle | `weavr agents start codex "stock.py dosyasını incele" --name review` |
| `weavr agents wait` | İşi bitene ya da bir şey sorana kadar bekler | `weavr agents wait review --timeout 600` |
| `weavr agents versions` | Kurulu ajanların sürümlerini ve her birinin nasıl güncellendiğini listeler | `weavr agents versions` |
| `weavr agents features` | Weavr'ın bir terminaldeki ajanla neler yapabildiğini gösterir | `weavr agents features api` |
| `weavr agents explain` | Weavr'ın ajanın ekranını nasıl okuduğunu gösterir | `weavr agents explain api` |
| `weavr agents template` | Weavr'ın bir aracı okuduğu şablonu yazdırır | `weavr agents template claude-code` |
| `weavr ask` | Buradaki ya da ekip arkadaşındaki bir ajana soru sorar | `weavr ask api "Hangi portu kullanıyorsun?"` |
| `weavr skill` | Weavr becerisinin nerede kurulu olduğunu gösterir | `weavr skill` |
| `weavr skill install` | Onu ajanlarının baktığı yere koyar ya da yeniler | `weavr skill install` |
| `weavr skill remove` | Kaldırır | `weavr skill remove` |
| `weavr mcp` | Ajan için Weavr'ın araçları; bunu sen değil, ajan başlatır | `claude mcp add weavr -- weavr mcp` |

`weavr agents start` ayrıca `--model` ve `--cwd` alır. `--timeout` saniye sayar; yazmazsan 300. Daha fazlası: [ajanlar](coding-agents.md).

## Paylaşım ve sorular

`<KİMLİK>` bir sorunun kimliğidir; `weavr inbox`, `weavr ask` ve `weavr conversation list` onu gösterir.

| Komut | Ne yapar | Örnek |
| --- | --- | --- |
| `weavr grant` ◆ | Bir terminali, çalışma alanını ya da buradaki her şeyi paylaşır | `weavr grant @deniz api --ask --duration 2h` |
| `weavr grant … --view` ◆ | Tek kişi tek bir terminali canlı izler, yazamaz | `weavr grant @deniz api --view --duration 15m` |
| `weavr grants` | Paylaştıklarını ve seninle paylaşılanları listeler | `weavr grants` |
| `weavr revoke` ◆ | Paylaşmayı tek kişiyle ya da `--all` ile herkesle bitirir | `weavr revoke @deniz api` |
| `weavr inbox` | Ekip arkadaşlarından gelen soruları listeler | `weavr inbox` |
| `weavr inbox show` | Bir soruyu ve taslak yanıtı gösterir | `weavr inbox show <KİMLİK>` |
| `weavr inbox accept` ◆ | Soruyu ajana verir | `weavr inbox accept <KİMLİK>` |
| `weavr inbox decline` ◆ | Reddeder | `weavr inbox decline <KİMLİK>` |
| `weavr inbox release` ◆ | Taslağı ya da kendi metnini gönderir | `weavr inbox release <KİMLİK> --text "4000 portu."` |
| `weavr inbox discard` ◆ | Taslağı atar | `weavr inbox discard <KİMLİK>` |
| `weavr conversation list` | Sorduğun soruları listeler | `weavr conversation list` |
| `weavr conversation show` | Birinin durumunu ve yanıtını gösterir | `weavr conversation show <KİMLİK>` |
| `weavr conversation cancel` | Hâlâ bekleyen bir soruyu geri alır | `weavr conversation cancel <KİMLİK>` |

`weavr grant` seçenekleri:

| Seçenek | Ne yapar |
| --- | --- |
| `--workspace` | Bir çalışma alanının bütün terminalleri, sonradan açılanlar da. Klasör yazarsan o çalışma alanı, yazmazsan bu |
| `--everything` | Bu bilgisayardaki bütün terminaller, sonradan açılanlar da |
| `--ask` | Terminali ve durumunu görür, ajanına soru sorabilir |
| `--view` | Bu tek terminali canlı izler, yazamaz; en çok bir saat. `--ask`, `--approve`, `--workspace` ya da `--everything` ile birlikte verilmez |
| `--capability` | Onun yerine tek bir şey: `discover`, `status` ya da `ask` |
| `--duration` | `30m`, `4h`, `7d` ya da `unlimited`; yazmazsan bir saat, `--view` ile 15 dakika |
| `--approve` | Sana ne sorulacağı: `both`, `questions`, `answers` ya da `nothing` |
| `--team` | O kişiyle birden çok ortak ekibin varsa hangisi |
| `--yes` | Paylaşmadan önce sormaz. `--view` ile çalışmaz; onun uyarısını bir insanın okuması gerekir |

Seçeneklerin anlamı: [paylaşım](sharing.md). Bir sorunun yolu: [sorular ve yanıtlar](questions.md).

## Ekipler

| Komut | Ne yapar | Örnek |
| --- | --- | --- |
| `weavr teams` | Ekiplerini listeler; etkin olan işaretlidir | `weavr teams` |
| `weavr team create` ◆ | Ekip kurar; sahibi sen olursun | `weavr team create "Shop"` |
| `weavr team use` ◆ | Etkin ekibi seçer | `weavr team use Shop` |
| `weavr team sessions` | Ekip arkadaşlarının seninle paylaştıklarını listeler | `weavr team sessions` |
| `weavr team members` | Üyeleri ve rollerini listeler | `weavr team members` |
| `weavr team computers` | Ekibin bilgisayarlarını ve her birinin burada nasıl tanındığını listeler | `weavr team computers` |
| `weavr team compare` ◆ | Bu bilgisayarı bir ekip arkadaşınınkiyle, telefonda okuduğun bir kodla karşılaştırır; `--enter` onun kodunu alır | `weavr team compare @elif` |
| `weavr team confirm` ◆ | Sen ona sorduktan sonra, yeni bir bilgisayarın gerçekten onun olduğunu söyler | `weavr team confirm @elif` |
| `weavr team invite` ◆ | Bir kişiyi ya da `--open` ile ilk geleni davet eder | `weavr team invite @elif --expires 7d` |
| `weavr team invites` | Henüz kullanılmamış davetleri listeler | `weavr team invites` |
| `weavr team uninvite` ◆ | Onlardan birini iptal eder | `weavr team uninvite <KİMLİK>` |
| `weavr team join` ◆ | Davetin koduyla ya da bağlantısıyla katılır | `weavr team join <KOD>` |
| `weavr team role` ◆ | Üyenin rolünü `admin` ya da `member` yapar | `weavr team role @elif admin` |
| `weavr team remove` ◆ | Üyeyi çıkarır | `weavr team remove @elif` |
| `weavr team leave` ◆ | Ekipten ayrılır | `weavr team leave` |
| `weavr team transfer` ◆ | Başka bir üyeyi sahip yapar | `weavr team transfer @elif` |
| `weavr team rename` ◆ | Ekibe yeni bir ad verir | `weavr team rename "Shop ve stok"` |
| `weavr team delete` ◆ | Ekibi herkes için siler | `weavr team delete` |

`<KİMLİK>`, `weavr team invites` komutunun gösterdiğidir; `<KOD>` ise sana gönderilen kod ya da bağlantı. Bunlar etkin ekip için, ya da `--team` ile adını yazdığın ekip için çalışır. Daha fazlası: [ekipler](teams.md), bilgisayarlar için [ekip mesajları](team-messages.md).

## Hesabın ve bu bilgisayar

| Komut | Ne yapar | Örnek |
| --- | --- | --- |
| `weavr login` ◆ | Bu bilgisayarda giriş yapar | `weavr login --name office` |
| `weavr logout` ◆ | Bu bilgisayarı hesaptan çıkarır; terminalleri sürer | `weavr logout` |
| `weavr logout --all` ◆ | Aynısını burada duran bütün hesaplar için yapar | `weavr logout --all` |
| `weavr accounts` ◆ | Bu bilgisayardaki hesapları listeler | `weavr accounts` |
| `weavr account use` ◆ | Burada duran başka bir hesaba geçer | `weavr account use deniz` |
| `weavr whoami` | Hesabı gösterir | `weavr whoami` |
| `weavr status` | Giriş yapılı ve bağlı olup olmadığını gösterir | `weavr status` |
| `weavr devices` | Hesabındaki bilgisayarları listeler | `weavr devices` |
| `weavr devices rename` ◆ | Birini yeniden adlandırır | `weavr devices rename office office-pc` |
| `weavr devices code` ◆ | Hesabındaki başka bir bilgisayarda yazılacak kodu, bu bilgisayarın kodunu gösterir | `weavr devices code` |
| `weavr devices confirm` ◆ | Yeni bir bilgisayarının gösterdiği kodu alır; mesajların oraya da gider | `weavr devices confirm "Laptop"` |
| `weavr devices remove` ◆ | Birini çıkarır; bağlantısı hemen kesilir | `weavr devices remove old-laptop` |
| `weavr remote` | Uzaktan erişimin açık olup olmadığını ve tarayıcıları gösterir | `weavr remote` |
| `weavr remote on` ◆ | Eşleştirdiğin tarayıcıları içeri alır | `weavr remote on` |
| `weavr remote pair` ◆ | Tarayıcında yazacağın kodu gösterir | `weavr remote pair` |
| `weavr remote off` | Bağlı tarayıcıları keser ve hiçbirini almaz | `weavr remote off` |
| `weavr remote forget` | Bir tarayıcıyı unutur | `weavr remote forget phone` |
| `weavr remote notices on` ◆ | Bir ajan bitince ya da bekleyince telefonların haber alabilir; başta böyledir | `weavr remote notices on` |
| `weavr remote notices off` | İstese de hiçbir telefona haber vermez | `weavr remote notices off` |
| `weavr remote messages on` ◆ | Bir telefonda ya da tarayıcıda ekip mesajlarını okuyup yazmanı sağlar; önce ne demek olduğunu söyler | `weavr remote messages on phone` |
| `weavr remote messages off` | Bunu birinden ya da hepsinden geri alır | `weavr remote messages off` |
| `weavr awake` | Ajan çalışırken bilgisayarın uyanık kalıp kalmadığını gösterir | `weavr awake` |
| `weavr awake --on` ◆ | O sırada, prize takılıyken uyanık tutar; başlangıçta böyledir | `weavr awake --on` |
| `weavr awake --off` ◆ | Her zamanki gibi uyumasına izin verir | `weavr awake --off` |
| `weavr daemon stop` | Yerel servisi durdurur. **Bütün terminaller biter** | `weavr daemon stop` |

Daha fazlası: [hesap](account.md), [terminallerin tarayıcıda](browser.md).

## Güncellemeler

| Komut | Ne yapar | Örnek |
| --- | --- | --- |
| `weavr update` ◆ | En yeni sürümü şimdi kurar ya da neden kuramadığını söyler | `weavr update` |
| `weavr update --check` | Yalnızca yenisi olup olmadığını söyler | `weavr update --check` |
| `weavr update --off` ◆ | Yeni sürümleri yalnızca sen isteyince kurar | `weavr update --off` |
| `weavr update --on` ◆ | Yeni sürümler kendiliğinden gelir | `weavr update --on` |

## Günlük sayım

| Komut | Ne yapar | Örnek |
| --- | --- | --- |
| `weavr count` | Günlük sayımın açık olup olmadığını ve tam olarak ne gittiğini gösterir | `weavr count` |
| `weavr count --on` ◆ | İzin verir | `weavr count --on` |
| `weavr count --off` | Bitirir | `weavr count --off` |

Evet demeden hiçbir şey gönderilmez. Daha fazlası: [sunucu ne görür](what-the-server-sees.md).

## Çıkış kodları

| Kod | Anlamı |
| --- | --- |
| `0` | Tamam |
| `1` | Beklenmeyen bir şey ters gitti |
| `2` | Komut doğru yazılmadı ya da bir ad birden çok terminale uyuyor |
| `3` | Reddedildi: izin yok ya da burada yapılamaz |
| `4` | Bulunamadı ya da ulaşılamıyor |
| `5` | Süre doldu |

Bunlar `weavr` komutunun kendi kodlarıdır. Biten bir programın panelinde yazan kod o programındır.
