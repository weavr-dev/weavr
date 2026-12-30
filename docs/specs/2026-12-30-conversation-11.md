# Spec: Giving a command to the team (`conversation-11`)

> Version: v2 · Slice: 11/? · Date: 2026-12-30 · Status: 🟡 Draft. The way and its rules marked ✅ are decided (2026-12-30, founder); the rest waits for approval · Module: `conversation` (surface: desktop app) · Step: B4
> Based on: WR-PRD-01, WR-SEC-01, WR-SEC-03, WR-SEC-06, WR-SEC-09, WR-SEC-10, WR-UI-05, ADR-0010, ADR-0026, ADR-0028

**Labels:** ✅ a decision, with its date · 🟡 a proposal of this spec, becomes ✅ when approved. Everything without a label is 🟡.

It follows [messages of a team](2026-12-25-conversation-4.md), [names while writing](2026-12-26-conversation-5.md), [commands that run by themselves](2026-12-28-conversation-8.md) and [the lock](2026-12-29-conversation-10.md).

## 1. Module boundary

### 1.1 Concepts owned

| Concept (code name) | According to `01` | Reason |
| --- | --- | --- |
| Team command (`team_command`) | There today: a word that its owner tied to a file and a terminal | Its instructions can now come from a teammate |
| Offer (`offer`) | New | The instructions of a command as its maker gave them to a team, in one to four messages |
| Maker (`maker`) | New | Whoever wrote the offer |

### 1.2 Boundary crossings

| # | What crosses | From → to | Shape |
| --- | --- | --- | --- |
| G-1 | An offer | Maker's app → service → computers of the team | Ordinary messages in the room of the team (3.2) |

Beside it only the name of a command that is on goes to teammates, as today (P-5). The service and the server do not know that offers exist. In which terminal it is, and which text of it was accepted, is told to nobody.

### 1.3 Interfaces expected

| Interface | Owner | Why |
| --- | --- | --- |
| Sending, waiting and the lock of messages | `conversation` | An offer has the same way and the same protection as every message |
| The names that a person shows (`conversation-5` G-1, N-1 to N-5) | `conversation` | Whoever wants to call a command finds who has it |
| Who wrote a message, from the list of known computers | `identity`, `conversation-10` | Who the maker is |

## 2. Problem, goal and scope

**Problem.** `/review` is a word that each person ties to a file of their own. Whoever writes it to a teammate reaches nothing unless that person has made the same command.

**Goal** (✅ 2026-12-30, decided by: founder). A maker gives a command to the team with one press. In the room it is one card. Each teammate reads it, chooses the terminal and turns it on. Only the maker changes it, and a change is used only after a new yes.

**Out of scope.** Files beside the text. Parameters. Giving a command from a phone, a browser or the command line. Giving it to one person only.

## 3. Behaviour

### 3.1 Four rules that carry the rest

The instructions of a teammate go to an agent that works with its owner's permissions. Until now only the message came from others; now the instructions can, too.

| # | Rule |
| --- | --- |
| S-1 | **Nothing is on by itself** (✅). An offer is a card and does nothing |
| S-2 | **Read, then on** (✅). The whole text is shown first. The button can be pressed once its end was on the screen. What was shown is what is kept, in a file of Weavr's own |
| S-3 | **A change is a new question** (✅). The accepted text goes on working until its person says yes to the new one |
| S-4 | **A teammate's command never runs by itself** in this version (✅). The switch of `conversation-8` is not there for it, and settings that say otherwise are not followed |

### 3.2 An offer is a message

An offer has to be readable for whoever has an earlier Weavr, a phone or a browser. So each of its messages is ordinary text:

```text
Here is the command "review" for the team. A newer Weavr can turn it on. (1 of 2)

Read the change that is named in the message …

weavr-command 1 review 1/2 5f0c2a9be1d34c77
```

| # | Rule |
| --- | --- |
| F-1 | The first line is a sentence in the language of the maker. The last line is for the app: format, name, part, and the id of this offer. Between them, each after an empty line, stands the text as it is |
| F-2 | Only a message in the room of a team, with a last line of exactly this form and a valid name, is an offer. Everything else stays the message that it is. A format with a higher number is shown as text |
| F-3 | **An offer calls no command.** In its text each word that begins with `/` gets a `\` before it, also in front of one that has some already; the reader's app takes one away. So an earlier app, which looks for `/review` in every message, finds none. An app that knows offers never looks in them for commands or names |
| F-4 | An offer has at most four messages of 8 KiB, which is about 31 KB of text. A longer one is refused before anything goes, with how much is too much |
| F-5 | Before cutting, the maker's app takes out what cannot be seen, as the service does with every message. A cut never falls within a character |
| F-6 | Parts belong together if maker, team, name, id and number of parts are the same. Of the same part the first one counts. Until all are there the card says "waits for the rest" and cannot be opened for turning on |
| F-7 | Of several offers of one maker with one name in one team, the one written last counts. Earlier ones are shown as a line without a button |

An id is made from the time and the text. It keeps parts apart and proves nothing: who wrote them is proved by the lock, and what they say is read.

### 3.3 Giving

"Give it to the team" stands at each of one's own commands, not at one that came from a teammate. It opens a window with the team, the name, the whole text as it goes out, and:

- always: "Everybody in Shop gets this text. Do not put passwords, keys or private paths into it." (✅)
- if the text seems to name files: "This text names other files: `docs/rules.md`. They do not go with it." (✅) At most three are named. It is a hint and stops nothing.

Only a press in this window sends (ADR-0010). A change of the file goes nowhere until its owner gives the command again. That is also how somebody who joined later gets it (✅). If one of the parts is refused, the maker sees that at the card, and gives the command again.

### 3.4 The card

The parts are one card, where its first message stands:

| Reader | The card says | Buttons |
| --- | --- | --- |
| Has none of it | "osman gave the team /review." | Read and turn on |
| Has an earlier text of it on | "osman changed /review. The one you turned on works until you say yes." | Read the new one |
| Has this very text on | "osman gave the team /review. It is on here." | Read |
| Parts are missing | "osman gave the team /review. It waits for the rest (1 of 2)." | — |
| The maker | "You gave the team /review." and how far it came, as at a message | Read |

The notice about a new message and the words for whoever hears the screen say the same sentence, never the raw text. An offer cannot be given to an agent as a message.

### 3.5 Reading and turning on

The window shows the name, the maker, the whole text, and: "These are osman's instructions. Your agent follows them with the permissions it has in the terminal you choose." If any part came without being encrypted, it says so in the words that messages have for it; such an offer, too, is only taken after reading (✅). Then the terminal is chosen, a certain one or the one in front.

| # | Rule |
| --- | --- |
| P-1 | An accepted command answers only to messages of the team it came from. With a card and a press, as today |
| P-2 | The line to the agent says that the instructions are the maker's and that its owner read and accepted them |
| P-3 | In the list of commands it stands with "from osman". Its terminal can be changed there and it can be removed. Its text, name and file cannot be changed there |
| P-4 | "Make it my own" copies the text into a new command of this person, under a name of their choice. It has no tie to the maker's, and everything that one's own commands can do |
| P-5 | **Its name is shown to teammates** like that of one's own commands, so that whoever types `/` finds who has it. The window for turning it on says "Your team sees that you have /review", with the switch "Teammates see its name", which is on at first and also stands in the list. The maker's app draws no list of who has it on |
| P-6 | If the message goes, from the room or by age, the accepted command stays. If the maker leaves the team, it stays, too, and nobody changes it any more |

### 3.6 The same name twice

**A person has one command of a name.** Whoever has `/review` already, their own or that of another teammate, reads in the window: "You already have a /review, from mert. Rename or remove that one first, or make this one your own under another name." Nothing is replaced silently. A new text of the same maker in the same team is no second command: it takes the place of the old one after the yes.

"The same maker" is the same account. If one of the two came without being encrypted, no account is known for it, and the name of the login decides; the window says that it came so.

## 4. Commands and screens

```text
Team panel
├─ Room → Card of an offer → Window "Read and turn on"
│                            ├─ maker, "not encrypted" if so
│                            ├─ whole text (scrolls)
│                            ├─ terminal
│                            └─ Close · Make it my own · Turn it on
└─ Commands → own one: Give it to the team → Window with the text that goes
            → a teammate's: "from osman", terminal, Read, Remove
```

Everything works with the keyboard alone.

## 5. Decisions

| Id | Decision | Status |
| --- | --- | --- |
| D-1 | A command is given as messages; nothing new at the server | ✅ 2026-12-30, founder |
| D-2 | Rules S-1 to S-4 | ✅ 2026-12-30, founder |
| D-3 | Nothing new in the service either: the form is text that the app reads. A field beside the text would be lost on the way that is not encrypted yet | 🟡 |
| D-4 | Four messages are the limit, about 31 KB instead of 32 KiB: the sentences in them need room | 🟡 |
| D-5 | One command of a name at a person | 🟡 |
| D-6 | Instructions of a teammate may reach an agent after its owner read and accepted them. It adds to ADR-0026 and becomes a record of its own with the change of `01`, `13` and `60` | 🟡 |

## 6. Acceptance criteria

| Id | Criterion | Based on | Test level |
| --- | --- | --- | --- |
| AC-1 | What is given arrives unchanged: any text, cut into one to four parts, in any order, joined again; also words with `/` and `\`, and empty lines at both ends | F-1, F-5, F-6 | Core |
| AC-2 | No message of an offer calls a command, in an app that knows offers and by the rule of earlier ones | F-3 | Core |
| AC-3 | A message that is nearly an offer stays a message. An offer in a room of two is a message | F-2 | Core |
| AC-4 | A text that needs a fifth message is refused, and nothing is sent | F-4 | Core, component |
| AC-5 | Parts of two people, of two offers or of two teams are never joined. With one missing it cannot be turned on | F-6 | Core, component |
| AC-6 | Before the yes nothing is written into the commands. The yes needs the end of the text on the screen | S-1, S-2 | Component |
| AC-7 | After a new offer the old text works until the yes, and the new one after it | S-3 | Component |
| AC-8 | A teammate's command does not run by itself, also with settings that say so | S-4 | Core, component |
| AC-9 | An offer of somebody else with the same name takes no command's place | 3.6 | Core, component |
| AC-10 | An accepted command does not answer to a message of another team. Its name is told to teammates while its switch is on, and not otherwise | P-1, P-5 | Core, component |
| AC-11 | The window for giving shows the warning always, and the hint if the text names files | 3.3 | Core, component |
| AC-12 | An offer that came without being encrypted says so in the window | 3.5 | Component |

## 7. Open questions

None.

## 8. Known gaps

- **A yes is only as good as the reading.** Weavr cannot judge what a text asks for. What limits it are the agent's own questions before it changes something, which Weavr never answers (WR-SEC-10).
- **The accepted file lies on its owner's computer** like the files of their own commands. A program that works there with their permissions can change it, as it can change those.
- **Names in the text** (`@deniz`) mark the messages as "for you" in an earlier app. Nothing is done by it.
- **Names are told to the teammates of all one's teams,** not of one: there is one list for each computer. So somebody of another team can find `/review` there and call it, and by P-1 nothing comes of it. Telling names for each team needs a change of the envelope and of the server, and waits for the wide way (9).
- **Whoever joins later** has to be given it again.

## 9. Later

The wide way was designed and put aside (2026-12-30): a team's commands as records of their own that reach everybody by themselves, also whoever joins later; versions, removal by the maker, a store at each computer, and a new kind of locked envelope. It is worth it when teams have many commands that change often. Offers can be taken over into it: the maker, the team, the name and the text are the same.
