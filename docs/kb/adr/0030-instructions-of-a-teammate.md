# ADR-0030: A teammate's instructions reach an agent only after its owner read them

- **Status:** Accepted (that a command can be given to the team, and points 1 to 4) · Proposed (the rest)
- **Date:** 2026-12-30
- **Decided by:** Founder; the points marked 🟡 are proposals
- **Related:** ADR-0010, ADR-0026, ADR-0028 · WR-SEC-03, WR-SEC-06, WR-SEC-09, WR-SEC-10 · threat 22

## Context

A team command is a word such as `/review` that each person ties to a file of their own. The message that calls it is a teammate's, the instructions are its owner's. So a teammate could say when an agent works and on what, but not how.

Teams want to have the same command without copying files about. Then the instructions, too, come from somebody else, and an agent follows them with the permissions of its owner. An instruction cannot be handed over as mere data the way a message is: it is there to be followed.

## Options

1. **Files are copied by hand,** as today. Nobody knows whose text it is, and every computer has another one.
2. **A command of a teammate is simply there and works.** An account that was taken over would then lead the agents of the whole team.
3. **It is given, read and accepted.** One more step for each person and each change.

## Decision

Option 3.

1. **Nothing is on by itself.** What a teammate gives does nothing until its reader turns it on.
2. **The whole text is shown first,** and what was shown is what is kept.
3. **A change is a new question.** The accepted text goes on working until its person says yes to the new one. Only the maker changes a command; whoever wants it otherwise makes a copy of their own.
4. **A teammate's command never runs by itself** in the first version. ADR-0026 stays for one's own commands.
5. 🟡 Only text travels: no file, path, terminal, permission or setting.
6. 🟡 Who the maker is comes from where every message has it, the list of known computers (ADR-0028). An offer that came without being encrypted says so, and is only taken after reading like any other.
7. 🟡 Teammates see the name of a command that is on, as with one's own, and its owner can hide it. They do not see which text was accepted, nor the terminal.
8. 🟡 Only a person gives a command to the team (ADR-0010), so a program in a terminal cannot reach the agents of others with it.

## The price

The yes is only as good as the reading, and Weavr cannot judge what a text asks for. After the yes, a teammate's message and a teammate's instructions can lead an agent together. What is left as protection: the press at each call, the agent's own questions before it changes something, which Weavr never answers (WR-SEC-10), and that nothing changes behind the owner's back.
