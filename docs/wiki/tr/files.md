---
title: Weavr'ın tuttuğu dosyalar
summary: Programlar nerede, çalışma alanların ve ayarların nerede, neyi silebilirsin.
order: 25
group: Güvenlik ve yardım
---

# Weavr'ın tuttuğu dosyalar

## Programlar

| Sistem | Klasör |
| --- | --- |
| Windows | `%LOCALAPPDATA%\Programs\weavr` |
| Linux, macOS | `~/.local/bin` |

İçinde `weavr` ve `weavr-core`, uygulama da kuruluysa `weavr-app` bulunur. Hepsi aynı klasörde durmalıdır. Mac'te uygulamayı `~/Applications/Weavr.app` açar.

## Çalışma alanların ve ayarların

| Sistem | Klasör |
| --- | --- |
| Windows | `%LOCALAPPDATA%\weavr\weavr\data` |
| Linux | `~/.local/share/weavr` |
| macOS | `~/Library/Application Support/dev.weavr.weavr` |

Başka bir klasör kullanmak için `WEAVR_HOME` değişkenini ayarla. Başka klasörü olan bir Weavr'ın kendi servisi, kendi terminalleri ve kendi hesabı olur.

| Bu klasörde | Nedir |
| --- | --- |
| `weavr.db` | Çalışma alanları, sekmeler, paneller ve terminallerin listesi |
| `settings.json` | Terminal arayüzünün ayarları |
| `app.json` | Masaüstü uygulamasının ayarları, sabitlenmiş terminaller, ekip komutları |
| `app-star.json` | Uygulamanın yıldızı daha önce isteyip istemediği |
| `account.json` | Bu bilgisayarda hangi hesap ve hangi ad olduğu. Parola ve anahtar yoktur |
| `accounts` | Burada duran öteki hesaplar; her birinin paylaştıkları ve eşleştirilen tarayıcıları. Parola ve anahtar yoktur |
| `in-keyring.json`, Linux'ta | Hangi girişlerinin masaüstünün anahtarlığında olduğu, adlarıyla. Parola ve anahtar yoktur |
| `grants.json` | Paylaştıkların |
| `conversations.json` | Ekip arkadaşlarınla sorular ve yanıtlar |
| `talk.json` | Ekip mesajları, her hesap için en çok 2.000 tanesi |
| `talk.json.unreadable-…`, `conversations.json.unreadable-…`, Linux'ta `in-keyring.json.unreadable-…` | Bunlardan okunamayan biri. Weavr onu kenara koyar ve yenisine başlar. Önceki mesajların, soruların ve yanıtların hâlâ onun içindedir. Her türden en yeni üçü kalır |
| `known-computers.json` | Ekip arkadaşlarının ve senin bilgisayarların, açık anahtarları ve her birinin nasıl tanındığı |
| `only-locked.json` | [Şifreli olmayan](team-messages.md) mesajlar artık alınmıyorsa vardır |
| `team-commands` | Ekip komutlarının yönergeleri, Weavr oluşturduysa. Ekip arkadaşlarından alıp açtıkların `from-teammates` içindedir |
| `remote.json` | Uzaktan erişimin açık olup olmadığı, eşleştirdiğin tarayıcı ve telefonlar, mesajlarını hangilerinin görebildiği |
| `notices.json` | Bu bilgisayarın telefonlarına bildirim gönderip gönderemeyeceği; bir kez değiştirdiysen |
| `history-bar.json` | Claude Code ve Codex'in geçmiş çubuğuyla açılıp açılmayacağı, bir kez değiştirdiysen |
| `update.json`, `update-app.json` | Güncellemelerin kendiliğinden gelip gelmediği ve hangi sürümün hazır olduğu |
| `awake.json` | Ajan çalışırken bilgisayarın uyanık kalıp kalmadığı, bir kez değiştirdiysen |
| `servers.json` | Eklediğin sunucuların adları |
| `jobs.json` | Belirlenen saatte başlayan işler ve görevleri |
| `artifacts.json`, `artifacts/` | Ajanların yayımladıkları, bunun ayarları ve Weavr'ın saklamasına izin verdiysen kopyaları |
| `count.json` | Günlük sayım için verdiğin yanıt ve bugün ne gittiği |
| `mods`, `designs` | Kurduğun ya da yazdığın modlar ve temalar |
| `mods-data`, `mods.json` | Modların sakladıkları ve onlara verdiğin izinler |
| `agents` | Ajanlar için kendi şablonların |
| `daemon.log` | Yerel servisin, hata bulmak için yazdıkları |
| `daemon.json`, `daemon.lock`, `app.lock`, `app.door`, Linux ve macOS'ta `weavr.sock` | Programların birbirini bulması için |

Bu dosyalar senin kullanıcına aittir. **Terminallerinde yazılanlar onlarda yoktur.** Biten bir programın son ekranı yalnızca bellekte tutulur ve servis durunca gider.

Bu bilgisayarın anahtarları o klasörde değildir. Sisteminin güvenli deposundadır.

## Ajanlarının klasörlerinde

[Weavr becerisini](coding-agents.md) kurduysan:

- `~/.claude/skills/weavr`
- `~/.agents/skills/weavr`

`weavr skill` nerede olduğunu gösterir. `weavr skill remove` onu kaldırır.

## Sıfırdan başla

Bu, çalışma alanlarını, ayarlarını, modlarını, mesajlarını ve eşleşmelerini siler. Proje klasörlerine dokunulmaz.

1. Hesabın varsa bütün hesaplardan çık: `weavr logout --all`.
2. Servisi durdur. Bütün terminaller biter: `weavr daemon stop`.
3. Çalışma alanlarının ve ayarlarının olduğu klasörü sil.

## Yedekle

Önce servisi durdur, sonra klasörü kopyala. Modları ve temaları başka bir bilgisayara taşımak için `mods` ve `designs` klasörlerini kopyalamak yeter.

Hesap kopyayla birlikte taşınmaz: anahtar ilk bilgisayarın güvenli deposundadır. Ötekinde giriş yap.

## Sırada

- [Sorun giderme](troubleshooting.md)
- [Güncelle ve kaldır](update-and-uninstall.md)
