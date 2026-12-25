# For coding agents

Mosaic is made for people and for the agents that work with them. An agent can't see a screen well, and it hasn't read a million programs in a new language. So Mosaic tells it what it needs, as text.

## Give it the skills

A skill is a folder with instructions that an agent reads when a task needs them. Mosaic has three. Copy those that you want to where your agent looks for skills, for example `.claude/skills/` for Claude Code or `.agents/skills/` for Codex:

```sh
git clone --depth 1 https://github.com/jay3332/mosaic
mkdir -p .claude/skills
cp -r mosaic/skills/mosaic .claude/skills/
```

## Give it this site

Every page here is also there as Markdown: put `.md` behind its address. [`llms.txt`](/llms.txt) lists all pages with a sentence about each.

## What helps it work

- `mosaic check --json` answers with every problem, its place, and edits that correct it. `mosaic fix` makes those that are certain.
- `mosaic outline` shows what a package has in few words, and `mosaic docs` finds a component by what it is for.
- `mosaic explain type.mismatch` shows a wrong and a right program for each [message](/reference/messages/).
- Mistakes that come from other languages, such as `useState` or `class`, are recognized, and the message says what it is called here.
- What an interface promises can be written into it, as a [`spec`](/guide/specs). Checking these promises is being written.

A command that shows a screen as text, `mosaic tree`, is designed but not written yet.
