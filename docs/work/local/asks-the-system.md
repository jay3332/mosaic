# What a program asks the system for
Status: ready
Updated: 2026-12-25 20:28 UTC
Paths: `docs/design/asks-the-system.md`, two lines in `docs/design/additions.md`

## Done

The design that the board wanted after `desktops-2`: the accent and the text size of the user, sleep and the end, messages with buttons and an answer, the clipboard in several forms, and the middle button. A program asks for each by using it, so there is nothing to declare, and what isn't used costs nothing. Nothing is built.

## How it was tested

It wasn't: it is a text. I compared it with what `mosaic_shell` can do, with `on stop` in chapter 14 and with the services in `std/core`. Nobody has checked its Mosaic code with a compiler, as half of the names don't exist yet.

## Questions

1. `text_scale` is a line in each program, which `mosaic new` writes, and no program follows the user's text size without it. That is the rule of the owner ("if requested by the programmer of course"), but older programs stay small for people who need large text. Is that right?

## To go on

Five steps in the order of the document. Each is a branch of its own.
