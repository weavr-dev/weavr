# Spec: A message waits at the server, and signs say how far it came (`conversation-12`)

> Version: v1 · Slice: 12/? · Date: 2026-12-30 · Status: 🟡 Draft. Both wishes and the points marked ✅ decided by the founder (2026-12-30); details under delegated approval · Module: `conversation` (with `relay`, `protocol`, `identity`; surfaces: desktop app, phone) · Step: B4
> Based on: WR-ARC-02, WR-SEC-03, WR-SEC-06, WR-SEC-07, WR-CODE-13, WR-CODE-15, WR-CODE-18, WR-UI-05, WR-UI-09, ADR-0010, ADR-0026, ADR-0028 · threats 4, 5, 10

**Labels:** ✅ a decision, with its date · 🟡 a proposal of this spec, becomes ✅ when approved. What has no label is 🟡.

It follows [messages of a team](2026-12-25-conversation-4.md), [the phone](2026-12-29-conversation-9.md) and [the lock](2026-12-29-conversation-10.md). The relay is a closed service; only what a client may rely on stands here.

## 1. Module boundary

### 1.1 Concepts owned

| Concept (code name) | According to `01` | Reason |
| --- | --- | --- |
| Held message (`held`) | New · proposed owner `relay` | A locked message or note that the server keeps for one computer until that computer has it, or its time is over |
| Sign (`sign`) | New · proposed owner `conversation` | How far one's own message came |
| Read note (`read`) | New · proposed owner `conversation` | A reader's word that they have seen a message |

### 1.2 Boundary crossings

| # | What crosses | From → to | Shape |
| --- | --- | --- | --- |
| G-1 | "Keep this for whoever is away"; what is held; "I am done with it" | Service ↔ server | 3.8 |
| G-2 | "I have it", "I have read it" | Reader's service → writer's | A locked note |
| G-3 | The sign | Service → surface | 4.7 |

## 2. Problem, goal and scope

**Problem.** Two people whose computers are never on together never reach each other. And below every message that waits stands "waits until this computer is on: @elif", which is long and says little.

**Goals** (✅ 2026-12-30, decided by: founder).

1. A locked message waits at the server for at most three days. It is deleted there as soon as it is delivered, or when the time is over.
2. Signs instead of words: still here, at the server, at everybody's computer, read by everybody, and not everybody got it in time.

**Out of scope.** What is not locked: it is never held. Questions and answers, shares, introductions and checks. Showing who read a message.

## 3. A message waits

### 3.1 What is held

| # | Behaviour |
| --- | --- |
| H-1 | Only a `sealed_talk`, and only for a computer that has a box in it. What goes unlocked until the last day waits at its writer, as today. In a message that goes both ways, the locked part alone is held |
| H-2 | The server holds the locked content once, and beside it one box for each computer that is away. When the last box goes, the content goes |
| H-3 | It is held for every computer that is away: also for a reader's second one, and for the writer's own others. Until now those missed it |
| H-4 | **Three days** from the moment the server took it, for each message and each computer. Sending it again renews the box and not the time |
| H-5 | The writer's computer keeps the message until a reader's computer has said that it has it, as today. If the server loses everything, only time is lost |
| H-6 | A note "I have it" or "I have read it" is held in the same way, for the same three days. Otherwise a writer whose computer is off at that moment would never learn it |

### 3.2 How it is delivered and deleted

1. A computer links and gets the lists of people and keys. Then it asks for what is held, and gets it, the oldest first, 20 at a time.
2. It writes each down, names them in `held_next`, and with that asks for the next ones.
3. The server deletes the boxes that were named, of the computer that named them and of no other. That it was sent is not enough: a computer can fall asleep in between. What comes twice is there once. What comes into the store while its reader has just linked goes there at once.

| What the reader's computer finds | Named in `held_next`? |
| --- | --- |
| It wrote it down, or had it already | Yes |
| It cannot be opened | Yes. The writer sends it again |
| Its writer waits for a confirmation, or is not in the list of the team yet (`conversation-10` N-3, M-3) | No. It comes again with the next link, which begins right after a confirmation |
| The clocks differ too much | No, for the same reason |
| It found no place | No |

### 3.3 Whom it does not reach any more

Everything is checked again at the moment of delivery, not only when it was taken.

| What happens meanwhile | What the server does |
| --- | --- |
| A reader leaves the team, or is taken out | Deletes what it holds of that team for their computers |
| The writer leaves the team | Deletes what it holds from them in that team. Readers would not take it (`conversation-10` M-3) |
| A computer is removed, by its owner or with a new login | Deletes what is for it and what is from it. The writer locks it again for the next computer once that one is known |
| An account is deleted | Deletes everything from it and for it, at once |
| The login of a browser or a phone ends | Nothing: nothing is ever held for them |
| A team is deleted | Deletes everything of it |
| A computer is added that was not there when the message was locked | Nothing: there is no box for it. The writer's computer locks the message again while it is on, as today |

### 3.4 After three days

The server deletes it. **The writer's computer goes on by itself for the rest of its fourteen days**, as today: it sends whenever both are on, and does not ask the server to hold it again. The sign turns yellow (4.1), and turns back if the message arrives after all.

### 3.5 What a longer time costs in safety

Today a message that was locked more than a day ago is refused, and its id is remembered for 16 days (`conversation-10` M-5). The id stops whoever recorded a message from bringing it again, and the day does so once the id is forgotten. The day also bounds how long a server that was taken over could hold back "please deploy" for a bad moment. A message that waited three days would be refused, so:

| # | New rule |
| --- | --- |
| L-1 | A message is taken up to **four days** after it was locked: three at the server, one for clocks that differ. Ahead of this computer's clock: one day, as today |
| L-2 | An id is remembered for **20 days**. A writer locks a message for the last time after 14, four more days it can be taken, and two are left for clocks. So no message can come twice |
| L-3 | **A command in a message that was written more than an hour ago does not run by itself** (ADR-0026). It shows its card. It may no longer fit, and because of H-3 another computer of the same person may have done it already |

**The price.** A server that was taken over can deliver a message four days late instead of one. It still cannot read, change, invent or repeat one. And whoever copies its database has the locked messages of up to three days, where until now they had to be recorded in passing. They open only with the key of a reader's computer, which is not there (ADR-0028, point 5).

### 3.6 Limits

| Limit | Value | What happens above it |
| --- | --- | --- |
| Held for one computer | 1,000 messages and notes, 8 MB | The new one is not held |
| Of these, from one account | 300 | The same, for this writer alone |
| Held from one account, for all | 2,000 | The same |
| Held in all, for everybody | 500 MB | The same, for everybody. The log says once an hour that there is no room, and nothing else |

**Nothing that is held makes room for something new,** or one person who writes much could push out what others wrote. What is not held waits at its writer, as today.

A message of 300 characters for ten people takes about 3 KB. A team that writes a thousand of them a day, all for people who are away, holds about 10 MB: no burden for the network or the database.

### 3.7 What the server stores and learns

| Stored, for three days at most | Known to it before? |
| --- | --- |
| Locked content and boxes | Passed through, never stored |
| Message id, when it was written, team, account and computer of the writer, computers of the readers, when it ends | Passed through, never stored |

**New for it:** how many messages wait for whom, at any moment of these three days.

- **Logs** have no content, no size and no number of messages of a person (WR-SEC-07).
- **The nightly copy of the database leaves held messages out,** content and boxes. After a restore the writers' computers send again what nobody confirmed (H-5).

### 3.8 The contract with the server

A feature of its own, `sealed.held.1`, in `hello` and `welcome`.

| Envelope | Direction | New |
| --- | --- | --- |
| `sealed_talk` | Device → server | `hold`: true if it may be held |
| `sealed_note` | Device → server | `hold` |
| `receipt` | Server → device | `held[]`: accounts for whom at least one computer's box is held. They are not in `missing` |
| `sealed_talk`, `sealed_note` | Server → device | `held_left`, only at what was held: how many of this answer come after it |
| `held_next` | Device → server | `done[]`: up to 50 pairs of writer's account and message id, or none to begin |

| # | A client may rely on |
| --- | --- |
| R-1 | Nothing is held unless the writer asked for it and the reader's computer named the feature the last time it linked. An older one would refuse it and blame the clocks |
| R-2 | What is held goes only to the computer it was locked for, and only while writer and reader are both in that team |
| R-3 | It is gone once its reader named it. After three days it is not given out any more, and deleted within minutes |
| R-4 | What is held comes only when a computer asks for it, and each once on a link |

A writer's computer does not send again what is in `held[]` until half a minute after the reader's computer has linked, as with a message that is on the way today.

## 4. Signs instead of words

### 4.1 The signs

They stand below one's own message, beside its time, only at the computer where it was written, and on a phone that shows that computer.

| Sign | Shape | It means | Words for whoever rests on it or hears the screen |
| --- | --- | --- | --- |
| Clock | A round clock, grey | It is still only here for somebody | Still on this computer. It goes as soon as it can. |
| One tick | One grey tick | For everybody who does not have it yet, it waits at the server | At the server. It goes on when their computer is on. |
| Two ticks | Two grey ticks | At a computer of everybody | At everybody's computer. |
| Two ticks, read | Two green ticks with a line below them | Everybody read it | Read by everybody. |
| Not everybody | A yellow triangle with an exclamation mark | Three days are over and somebody does not have it | Not everybody has it yet. Weavr goes on trying until 13 January. |

- **Not by colour alone:** each has another shape.
- It is no button. A keyboard reaches its words in the actions of the message. A change moves nothing.
- In a room of two the words are about one person: "At elif's computer.", "elif has read it."

**One sign for many readers.** The one who is furthest behind decides: if four of five have it and one copy waits at the server, there is one tick. Yellow comes three days after the message was written. After fourteen it stays, with other words: "Not everybody got it. Weavr does not try any more."

### 4.2 What stays in words

Everything that asks its person for something stands below the message as today, beside the sign:

| Case | |
| --- | --- |
| Another key there; a computer that is not in the server's list, or waits for a confirmation; Weavr too old there; not encrypted | As in `conversation-10` |
| Refused | The reason, without a sign |
| Everybody who was to read it has left the team | "not in the team any more" |

What goes away: "waits until this computer is on: @elif", "on its way" and "waits" without a reason.

### 4.3 What counts as read

| # | Behaviour |
| --- | --- |
| D-1 | **A message is read when it stops being unread:** its room is open, in a window that is in front. That is today's rule. A notification, a number in the list and a card over the terminals are not reading |
| D-2 | On a phone or in a browser it is read when it was on the screen there (`conversation-9` M-3). The owner's computer tells it, not the phone |
| D-3 | A command that ran by itself does not make its message read |
| D-4 | One computer of a person is enough, for "has it" and for "read" |
| D-5 | What was read before this version, or while the switch was off, is not told later |

A room that is opened counts as read as a whole. More exact would mean to follow where somebody looks.

### 4.4 Who tells it, and the switch

| # | Behaviour |
| --- | --- |
| T-1 | The reader's computer tells the writer's computer, with a locked note. The server cannot tell what is in it |
| T-2 | **"Tell that I read"**, in Settings → Team, on at first (✅). It is the computer's, and holds for the phones that read through it |
| T-3 | **It works both ways:** whoever does not tell does not see it of others either. Their messages end with two grey ticks |
| T-4 | How that is kept: each message carries, inside the lock, whether its writer wants to know. A computer with the switch off does not ask, so nobody tells it anything, and it tells nobody. Nobody has to be told how the switch stands |
| T-5 | Turning it off holds at once, also for what was read and has not left yet. What was told before stays told |
| T-6 | Notes are gathered for up to ten seconds, one for each writer's computer, with as many messages in it as 512 bytes have room for, some ten or more. Notes for "has it" and for "read" are filled up to that same length. Whatever cannot leave stays, over a restart too, and goes on the next link |
| T-7 | With one reader who does not tell, a message ends with two grey ticks. Nothing says why |

**What the server sees of reading:** that one computer sends another a note, not which of the two. By the time it can guess: one an hour after the message is probably "read". With the switch off there is none.

### 4.5 What the writer's computer keeps

Beside each message, in the same file: who was meant to read it, and for each of them since when the server holds it, since when they have it and since when they have read it, by this computer's clock, or that they left.

- **It is not shown for now** (✅), and no surface, phone or mod can ask for it: they get the sign alone. To show it later needs a field in the contract and no change to what is kept.
- It goes with the message, and is in no log.

### 4.6 A team that changes meanwhile

| What happens | The sign |
| --- | --- |
| Somebody joins after it was written | Does not count: they are no reader of it |
| Somebody leaves before they had it or read it | Does not count any more. The others decide; if none of those read it, it is not read |
| A reader has a new computer, and had the message at the old one | Nothing: they had it |
| All readers left | No sign, and the words of 4.2 |

### 4.7 Between the service and its surfaces

One's own message gets `sign` (`here`, `server`, `arrived`, `read`, `late`, `given_up`) and `tries_until`. The switch gets a request to read it, for everybody, and one to change it, which is a person's (ADR-0010). Both come with the next free number of the local contract. The phone gets `sign` in `talk_page` and `talk_change`, beside `state`, which stays.

## 5. Older versions beside it

| Older | What happens |
| --- | --- |
| The server | It does not name `sealed.held.1`. Nothing is held, all is as today. The sign goes from the clock to two ticks, without one tick between them |
| The reader's Weavr | Nothing is held for it. It confirms as today, and never tells that it read |
| The writer's Weavr | It does not ask to hold, and gets no read notes, because its messages do not ask for them |
| The app beside a newer service | It gets no `sign` and shows today's words |
| The service beside a newer app | The same, and the switch is not there |
| The phone | It shows today's words by `state` |

## 6. The privacy page (draft)

It changes before the first message is held. It replaces the paragraph about messages, and takes "messages" out of the sentence that says that nothing is stored.

> **en** Messages are kept on the computers of those who wrote them and got them, the newest 2,000. If the computer of a reader is off, an encrypted message waits on our server, for three days at most, in the encrypted form in which it left the computer. We delete it there as soon as that computer has it, or when the three days are over, and our nightly copy of the database leaves it out. Until then our server also keeps who wrote it and when, for which people and computers it is, and in which team. We can read these. After that it goes on waiting on the computer of the writer, for 14 days in all. A message that is not encrypted never waits on our server. Your computer tells the writer's computer, encrypted, that a message arrived and that you read it; in the settings you can turn off that it tells that you read it. Your teammates' computers learn when one of yours has connected.

> **tr** Mesajlar, yazanların ve alanların bilgisayarında durur, en yeni 2.000 tanesi. Alıcının bilgisayarı kapalıysa şifreli bir mesaj, bilgisayardan çıktığı şifreli haliyle, en çok üç gün sunucumuzda bekler. O bilgisayar mesajı alınca ya da üç gün dolunca sunucudan sileriz; veritabanının gece alınan kopyasına da girmez. Sunucumuz o zamana kadar mesajı kimin ne zaman yazdığını, hangi kişilere ve bilgisayarlara gittiğini, hangi ekipte yazıldığını da tutar. Bunları okuyabiliriz. Sonrasında mesaj, yazanın bilgisayarında beklemeye devam eder; hepsi birlikte 14 gün. Şifreli olmayan bir mesaj sunucumuzda hiç beklemez. Bilgisayarın, mesajın geldiğini ve okuduğunu yazanın bilgisayarına şifreli olarak bildirir; okuduğunu bildirmesini ayarlardan kapatabilirsin. Bilgisayarlarından biri bağlanınca ekip arkadaşlarının bilgisayarları bunu öğrenir.

It says in which form a message waits, and not that the server cannot read it (ADR-0028, point 8). The wiki page about what the server sees changes with it.

## 7. What the founder has to decide

🟡 Built with these answers since 2026-12-30, under the founder's yes to the plan; each can still be changed.

| # | Question | Advice |
| --- | --- | --- |
| Q-1 | Does the writer's computer go on after three days, up to fourteen, without asking? | **Yes.** It costs nothing, and somebody back from a week off still gets it |
| Q-2 | From what age of a message on does its command show the card, although its owner lets it run by itself? | **One hour.** Later "/deploy" may be wrong, and with two computers it would run twice. Today it runs at any age |
| Q-3 | Whoever does not tell that they read: do they see it of others? | **No.** It is fair, and people know it so from elsewhere |
| Q-4 | In a team, one reader who is behind keeps the whole sign back. Is that wanted? | **Yes.** The other way round, two ticks would be wrong for somebody. |
| Q-5 | May the privacy page say that a message waits "encrypted", before the review? | **Yes.** People have to know what is stored and in which form |
| Q-6 | May the wider time (3.5) go into the first release that locks messages? | It did not: that release was through its tests. It is the first change after it. So R-1 is what keeps a message from a computer that would refuse it |

## 8. Decisions

| Id | Decision | Status |
| --- | --- | --- |
| B-1 | A locked message is held at the server for at most three days and deleted when it is delivered. It replaces `conversation-4` S-1 and `conversation-10` R-1 for locked messages | ✅ 2026-12-30, decided by: founder |
| B-2 | Five signs; everything that asks for something stays in words | ✅ 2026-12-30, decided by: founder · 🟡 shapes and words |
| B-3 | Who got it and who read it is kept at the writer's computer and not shown for now | ✅ 2026-12-30, decided by: founder |
| B-4 | "Tell that I read" is on at first and can be turned off | ✅ 2026-12-30, decided by: founder · 🟡 both ways |

What B-1 changes needs a record beside ADR-0028, whose context says that the server keeps no messages, and changes in `60`, `10` and `01`: a pull request of the knowledge base.

## 9. Acceptance criteria

| Id | Criterion | Based on | Test level |
| --- | --- | --- | --- |
| AC-1 | Writer on, reader off; then writer off, reader on: the message is there. When the writer is back, the sign is right, without a new sending | 3.1, H-6 | End to end |
| AC-2 | Something not locked is never held, also when the same message has a locked part | H-1 | Component; privacy |
| AC-3 | A link that breaks before the message was named gives it again, once in the list. After that it is in no table. Of two links of one computer the newer one gets everything | 3.2 | Component |
| AC-4 | Each row of the table in 3.2; one from an unconfirmed computer comes right after the confirmation | 3.2 | Component |
| AC-5 | Each row of the table in 3.3, also when it happens between taking and delivering | 3.3, WR-SEC-04 | Permission matrix |
| AC-6 | Just below and just above three days; sending again does not make it longer | H-4, WR-TEST-02 | Component |
| AC-7 | Taken just within four days and refused just beyond; ahead, one day. The same id on the 19th day is refused, also when its first copy left the list | L-1, L-2 | Core |
| AC-8 | A command that may run by itself runs just below an hour after it was written and shows its card just above | L-3 | Core |
| AC-9 | Each limit at its value and one above: what is above waits at its writer, nothing held is gone, and other writers are still held for the same computer | 3.6 | Component |
| AC-10 | No content, size or number of messages of a person is in a log; the copy of the database has neither content nor boxes | 3.7 | Privacy |
| AC-11 | The server's store is emptied while messages wait: all arrive once both are on | H-5 | End to end |
| AC-12 | Each sign for one reader and for three in every mixture; the one furthest behind decides | 4.1 | Core |
| AC-13 | Each row of 4.6 | 4.6 | Core |
| AC-14 | Read with the room open and the window in front; not behind another window, by a notification or by a command that ran | 4.3 | Component |
| AC-15 | The switch off at the reader: nothing is sent. Off at the writer: nothing is asked, and nothing comes. A note that comes all the same changes nothing | 4.4 | Component |
| AC-16 | Who read a message is in no answer to a surface, a phone or a mod | B-3 | Permission matrix |
| AC-17 | From inside a session the switch cannot be changed | ADR-0010 | Permission matrix |
| AC-18 | Each row of section 5 | WR-CODE-18 | Contract |
| AC-19 | Signs can be told apart without colour and have words for a screen reader, in both languages, with large text; a change moves nothing | 4.1 | Component |

## 10. Slices, the smallest first

Sizes are in pull requests of about 400 lines.

| # | Slice | `weavr` | Server | `weavr-app` | Phone |
| --- | --- | --- | --- | --- | --- |
| 1 | The wider time and the older command (3.5). | 1 | – | – | – |
| 2 | Signs without "read" and without the server: clock, two ticks, yellow | 1 | – | 1 | 1 |
| 3 | The server holds messages and notes; one tick; the privacy page and the wiki | 2 | 3 | – | – |
| 4 | "Read", the green ticks and the switch | 1 | – | 1 | – |
| | **Together: 11, and one for the knowledge base** | 5 | 3 | 2 | 1 |

- 1 comes first, best with the first release that locks. 2 and 3 do not wait for each other. 4 needs 2, and without 3 works only while both are on.
- In 3 the server goes first: it holds nothing until a computer asks. Of its three pull requests one is the store with its limits and its deletions, one is the delivery, and one is the privacy page with the copy of the database. That one goes live before anything is held.

## 11. Known gaps

- **A computer that was taken out here and not by the server** (`removed_here_only`) can still fetch what was held for it before, for three days at most. A stolen computer should therefore be taken out where the server answers.
- A message is held for the computers that were known when it was locked. One that is confirmed later gets it only when the writer's computer is on.
- What somebody read at one computer stays unread at their others.
- A read note that is lost, or not held because of a limit, is not sent again: the message keeps two grey ticks.
- The terminal interface and the command line have no messages and no signs.

[Documentation index](../README.md) · [Modules](../kb/13-modules.md) · [Security](../kb/60-security.md)
