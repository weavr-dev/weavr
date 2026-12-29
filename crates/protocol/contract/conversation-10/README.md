# Messages that only the computers of their readers can open

What a second implementation of `conversation-10` checks its envelopes against. The accepted examples are in [`v1`](../v1), what has to be refused is in `refused.json`, and what becomes of boxes that go nowhere in `boxes.json`. The boxes and contents in these are made-up bytes of the right length that nobody can open. What can be opened is in `vectors.json`, for the two ends: the server needs nothing of it.

Both sides name `sealed.1` in `hello` and `welcome`. The four new types go only between sides that did.

| Example in `v1` | Direction | What it shows |
| --- | --- | --- |
| `hello-team-key`, `welcome-sealed` | Each way | The feature, and `team_key`. `hello` and `welcome` are those from before, and stay valid |
| `computers` | To a device | The people of the team that `team_id` names. `mert-pc` has no key. `more`: another envelope for the same team goes on with it |
| `computers-own` | To a device | Without `team_id`: the account of this link |
| `sealed-talk` | To the server | For two people and another computer of the writer |
| `sealed-talk-read` | To one reader | The same message, with the box of that computer alone |
| `sealed-talk-later` | To the server | With fields that nobody knows yet: it is read as `sealed-talk` |
| `receipt-sealed` | To the writer | The receipt of `talk`, without anything new |
| `key-check` | Each way, passed on | The first of three messages |
| `sealed-note`, `sealed-note-earlier` | Each way, passed on | The second is locked with the key of an earlier registration, `by` |

## Form

- **Bytes** are hexadecimal digits in small letters. So one value has one form, and two keys are the same if their texts are.
- **`key` is always there.** `null` says that a computer has none. Without the field the envelope is refused.
- **`computers` in several envelopes:** those for one team come one after another, all but the last with `more`. A person stands in one of them with all their computers. What came before is replaced once the last one is there.
- **`device`** in `key_check` and `sealed_note` is the computer it goes to. From which one it comes, the server writes into the envelope, as always.
- **Fields that are not known** are passed over, and not passed on.

## Limits

| What | At least | At most |
| --- | --- | --- |
| Boxes of a message | 1 | 100, each computer once |
| Accounts in `to` | 1 | 200, each once |
| Box of a message | 112 bytes | 112 bytes |
| `content` | 17 bytes | 8,720 bytes: a text of 8 KiB, 512 for the line before it, 16 for the seal |
| Box of a note | 49 bytes | 16,432 bytes: a message of 16 KiB and the 48 that Noise adds |
| `data` of a check | 1 byte | 256 bytes |
| `step` | 1 | 3 |

With ids of 64 letters the largest of them stays below the 64 KiB of an envelope.

## `boxes.json`

Between the locking of a message and its arrival at the server a computer can leave an account, or a person the team. That is no fault of the message:

- **The server drops only the box** of a computer that now belongs neither to an account in `to` nor to the writer. All others are passed on.
- **The answer is the receipt,** as always: `on_the_way` has the readers who were sent it, `missing` those in the team who were not, `gone` those who are no longer in it.
- **It is the receipt also when no box is left,** never an `error`: with an error the message would end for good. So its writer can lock it again for whoever has not said that they have it. Only a reader's own note says that.

`computers_now` has the people of the team and their computers when the message arrives; all of them are linked. Each case has the message as it was `sent`, the computers it is `passed_on` to, and the body of the `receipt`.

`not_available` is the answer to a message for a team that its writer is not in, and to a note or a check for a computer that is neither one's own nor a teammate's.

## `vectors.json`

The lock of section 4.1: the same input gives the same bytes in every implementation. These were made by a second program, written from the specification of Noise and the text of 4.1, and Weavr has to come to the same.

| Part | What it is |
| --- | --- |
| `computers` | Five made-up computers with both halves of their keys |
| `published_k` | Two examples of `Noise_K_25519_AESGCM_SHA256` that others published, each its first message. `source` says whose |
| `talks` | Messages: what is `inside`, the locked content, its digest, and for each reader the prologue and the box |
| `notes` | One of each kind |
| `check` | The code, the key it stands for, and the three messages |
| `refused` | Locked with the right keys, and still not to be taken. `why` says what is wrong |

**One-time keys and content keys are fixed here and nowhere else.** A program makes new ones for each box and for each locking, and has no way to be given them.

What 4.1 leaves open, and these settle:

- **The line before the text** has either `"to_all":true` or `"to":"acc_…"`, never both. Times are UTC in whole seconds. Everything after the first line end is the text.
- **A note** names its kind in `type`: `kept`, `introduction` or `known`. A kind that is not known is passed over, and is no box that somebody made up. A key in a note is as good as one in `computers`: one that protects nothing makes the whole note invalid. An introduction names each computer once, as there or as gone.
- **The prologue of a check** has five line ends: name, `check`, account and device of the computer at which the code is typed, account and device of the one that shows it. It has no team and no message id. None of the three messages carries anything.
- **A one-time key** with which every exchange gives zero is refused too, in a box and in the first two messages of a check.

## `refused.json`

- **`refused`**: each example is one of those above with one thing changed, which `why` names. `to` says who has to refuse it: the server, or the device that gets it. `answer` is the code of the `error` that the server answers with; `null`: there is no answer, and the envelope is not taken. A `hello` with a key that is not valid is an exception: only the key is not taken, and the link goes on without one.
- **`weak_keys`**: public keys with which every exchange gives zero. They have the right form, so only computing with them finds them. They count as not valid everywhere: in `hello`, in `computers`, when locking and when opening.

`limit_exceeded` is no answer to something too large: a device takes it as "later" and sends the same again.
