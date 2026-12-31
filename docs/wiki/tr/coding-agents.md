---
title: Ajanlar
summary: Weavr hangi kodlama ajanlarını tanır, durumları ne demek, bir ajan nasıl başlatılır, ajanlar birbirine nasıl sorar.
order: 7
group: Kullanım
---

# Ajanlar

Weavr kendi ajanını getirmez. Senin kurduğun kodlama ajanlarıyla çalışır; onlar da kendi araçlarındaki hesabını ve ayarlarını kullanır.

## Weavr hangi ajanları tanır

| Ajan | Komutu | Durumunu gösterir | Weavr başlatabilir | Burada `weavr ask` sorusunu yanıtlar |
| --- | --- | --- | --- | --- |
| Claude Code | `claude` | Evet | Evet | Evet |
| Antigravity | `agy` | Evet | Evet | Evet |
| OpenCode | `opencode` | Evet | Evet | 2. sürümden başlayarak |
| Codex | `codex` | Evet | Evet | Hayır |
| Qwen Code | `qwen` | Evet | Evet | Hayır |
| Gemini CLI | `gemini` | Evet | Evet | Hayır |
| GitHub Copilot | `copilot` | Evet | Evet | Hayır |
| Cline | `cline` | Evet | Komutunu kendin yaz | Hayır |
| Cursor | `cursor-agent` | Evet | Evet; Windows'ta ilk görevsiz | Hayır |
| Pi | `pi` | Evet | Evet, ilk görevsiz | Hayır |
| Goose | `goose` | Evet | Evet, ilk görev ve model verilmeden | Hayır |
| Kimi Code | `kimi` | Evet | Evet, ilk görevsiz | Hayır |

Pi ve Goose, sana sormadan dosya değiştirebilir ve komut çalıştırabilir; bu araçlar kurulduğunda böyle ayarlıdır. Bu yüzden Weavr onlara ilk görev vermez: görevi terminallerine sen yazarsın.

Uygulamanın **Yeni terminal** penceresi, bu bilgisayarda kurulu olan ve Weavr'ın başlatabildiği ajanları sunar; ötekiler için bir kabuk aç ve komutunu yaz. Bu pencereden en çok başlattığın en üstte durur. Yalnız senin buradan başlattıkların sayılır ve sayılar bu bilgisayarda kalır.

Başka her program da Weavr'da çalışır. Yalnızca durumu görünmez.

Weavr bir terminaldeki ajanla neler yapabiliyor:

```sh
weavr agents features api
```

## Ajan başlat

- **Uygulama:** sekmelerin solundaki **+** ya da `Ctrl+Shift+N`. Nerede açılacağını, sonra ajanı seç.
- **Terminal arayüzü:** `Ctrl+B`, sonra `C`.
- **Bir kabukta:** komutunu yaz, örneğin `claude`. Weavr onu tanır.
- **Komutla**, istersen ilk göreviyle ve adıyla birlikte:

  ```sh
  weavr agents start claude-code "Testleri çalıştır, bozulanı düzelt" --name tests
  ```

Ajan bilgisayarda senin izinlerinle çalışır ve kendi izinlerini, Weavr dışında olduğu gibi, sana sorar.

Kurduğun bir ajan listede yoksa [sorun giderme](troubleshooting.md) sayfasına bak.

## Durumlar ne demek

| Durum | Anlamı |
| --- | --- |
| çalışıyor, düşünüyor, araç çalıştırıyor | İşi var. Bir şey yapman gerekmez |
| seni bekliyor | Bir şey sordu ya da izin istiyor. Yalnızca sen ilerletebilirsin |
| bitti | İşini bitirdi, sen henüz bakmadın |
| arka planda çalışıyor | Kendi sırası bitti ama başlattığı bir şey hâlâ sürüyor |
| boşta | Bir sonraki görevi bekliyor |

Weavr durumu, ajanın ekranında gösterdiklerinden okur. Ajanın aracı güncellenince bu bir süre yanlış olabilir. Weavr'ın ne gördüğünü şu komut gösterir:

```sh
weavr agents explain api
```

### Seni bekleyene git

Uygulamada `Ctrl+Shift+G`, terminal arayüzünde `Ctrl+B` ve ardından `g`. Sıradaki için yeniden bas.

Kısa bir ileti de gelir; uygulamada, penceresi önde değilken bir Windows bildirimi. Bildirim terminalin adını söyler, ekrandakini asla göstermez. Her birini nasıl kapatacağın [ayarlar](settings.md) sayfasında.

## Arka plan işi ve alt ajanlar

Ajan, kendi işinin yanında süren bir komut, bir izleyici ya da bir alt ajan başlatabilir. Bunlar terminal listesinde ajanın altında durur. Uygulamada üçten çoğu, açabildiğin tek satırda toplanır.

Böyle bir satıra tıklayınca ne yaptığını görürsün; bunun için aracın, Weavr'ın okuyabildiği bir kayıt tutması gerekir. Bugün bunlar Claude Code ve Antigravity. Öteki araçlarda tıklama seni ajanın terminaline götürür.

Codex komutlarını yalnızca sayı olarak gösterir; bu yüzden listede adları olmaz. Alt ajanlarının adı görünür.

## Sohbet olarak ajan

Masaüstü uygulamasında Claude Code terminal yerine sohbet olarak sürebilir. Bu deneyseldir: önce **Ayarlar → Deneysel → Sohbet görünümü**nü aç. Sonra ajana sağ tıklayıp **GUI**'yi seç. Aynı yerdeki **CLI** terminale geri götürür.

- Konuşma gidişte de dönüşte de aynı kalır. Weavr, Claude Code'u kapatıp o konuşmayla yeniden başlatır.
- Geçiş ancak ajan boştayken ve daha önce bir şey konuşulduysa olur. Terminalde yazıp göndermediğin bir metin varsa Weavr önce sorar.
- Sohbet **Onay iste** ile başlar: onay gereken her adımdan önce komutun ya da değişikliğin tamamını görür, **Bir kez izin ver** ya da **Hayır** dersin. **Düzenlemeyi kabul et** ve **Yalnız plan** da yanındadır. Bütün soruları atlamanın bir yolu yoktur. Terminale dönünce Claude Code kendi başlangıç modunda olur.
- Pencereyi kapatmak hiçbir şeyi sonlandırmaz. Yalnız bu terminalin paylaşımı biter, çünkü sohbet paylaşılamaz.
- Süren bir tur sohbette henüz durdurulamaz ve sohbeti yalnız masaüstü uygulaması gösterir.

## Listele ve bekle

Uygulamada terminal listesi her ajanı durumuyla gösterir. Komutla:

```sh
weavr agents
weavr agents wait tests
```

İlki aynı listedir. İkincisi ajan işini bitirince ya da bir şey sorunca döner; bir betikte işe yarar.

## Bir ajana soru sor

```sh
weavr ask api "Migration dosyaları nerede?"
```

Hangi ajanların yanıtladığı yukarıdaki tabloda. Codex yanıtlamaz: Weavr yalnızca komut çalıştırmadan okuyabilen bir araca sorar. OpenCode'un yeni bir sürümü önce denetlenir; bu bir kez birkaç saniye sürer.

Kendi bilgisayarındaki bir ajan için bu, **yalnızca okuyan ayrı bir çalıştırma** başlatır. Gördüğün ajanın işi bölünmez, hiçbir şey değişmez. Yanıt en çok 300 saniye beklenir; `--timeout` bunu değiştirir.

Bir **ekip arkadaşının** ajanına sormak başka türlü işler: bkz. [sorular ve yanıtlar](questions.md).

## Weavr becerisi

Beceri, ajanlarına başka hangi ajanların olduğunu ve onlara nasıl soracaklarını öğreten kısa bir metindir. Onunla `web` projesindeki ajan, bir alanın adını tahmin etmek yerine `api` projesindekine sorabilir.

Uygulamada, becerisi olmayan bir ajan çalışınca bir satır onu önerir: **Yükle** düğmesine bas. Komutla:

```sh
weavr skill install
```

- `~/.claude/skills/weavr` ve `~/.agents/skills/weavr` klasörlerine konur. Claude Code, Codex, Antigravity ve OpenCode oraya bakar.
- Hesap istemez.
- O sırada açık olan bir ajan onu ancak yeniden başlayınca görebilir.
- Elle değiştirdiğin kopyaya dokunulmaz; `--force` eklersen değiştirilir.

Geri kaldırmak için:

```sh
weavr skill remove
```

### Ajan için Weavr'ın araçları (MCP)

MCP konuşan bir ajan Weavr'ın araçlarını doğrudan kullanabilir. Claude Code için:

```sh
claude mcp add weavr -- weavr mcp
```

Böylece ajanları listeleyebilir, durumlarına bakabilir, birine sorabilir, birini başlatabilir ve bekleyebilir.

## Weavr'ın tanımadığı bir ajan

Weavr her aracı bir şablonla, küçük bir JSON dosyasıyla okur. Bir tane de sen yazabilirsin:

1. Örnek olarak hazır birini yazdır:

   ```sh
   weavr agents template claude-code
   ```

2. Kendininkini [Weavr'ın kendi klasöründeki](files.md) `agents` klasörüne kaydet.
3. Weavr'ın ekranı nasıl okuduğuna `weavr agents explain` ile bak.

## Sırada

- [Ekipte sorular ve yanıtlar](questions.md)
- [Bütün komutlar](commands.md)
