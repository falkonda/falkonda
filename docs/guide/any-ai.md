# Let an AI do the work

You don't need an AI: Falkonda places, routes and makes cases without one. But any AI that can use your computer can work with Falkonda for you,
such as Claude Code, Codex, Gemini CLI or Cursor. You say what you want in your own words, and it uses Falkonda.

## Once

1. Open a terminal, type this and press `Enter`:

```sh
ecad skill --install
```

2. Close your AI program and start it again.

Now it knows how to use Falkonda. The page it reads always fits the version that you have, also after an update.

## Then

Write what you want, such as:

- "Make me a night light with a coin cell, a switch and a warm white light."
- "Here is my board. Make a case for it that I can print, with walls of 2.5 mm."
- "Make a wall holder for a pipe of 32 mm with two screws, and a picture of it."

You get files that open in Falkonda, so you can look at them and change everything yourself.

## Another AI

`ecad skill` prints the page. Give it to any AI that can type commands. It is written in an [open format](https://agentskills.io) that belongs to
no company. An AI that opens one of our repositories finds it there by itself:

| | |
| --- | --- |
| All of Falkonda | [the skill](https://github.com/falkonda/falkonda/blob/main/.agents/skills/falkonda/SKILL.md) |
| Circuit boards alone | [the skill](https://github.com/falkonda/falkonda-ecad/blob/main/.agents/skills/ecad/SKILL.md) |
| 3D parts from a script | [the skill](https://github.com/falkonda/PartScript/blob/main/.agents/skills/partscript/SKILL.md) |

## Good to know

- An AI makes mistakes. Look through what it made before you order or print it, as you would with your own work.
- **What the AI looks at, it may send to its maker.** Falkonda itself sends nothing.
- No longer wanted? `ecad skill --remove` takes it away.
- *The AI says that it does not know Falkonda:* start it again, and say "Use the skill falkonda".
