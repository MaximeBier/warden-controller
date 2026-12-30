# 7. Text, colours and characters

## Codes

Codes start with `$` and work in nicknames, chat, track names, server names and labels. ([manialink]) **V** 2026-12-27

| Code | Effect |
|---|---|
| `$rgb` | colour, one hex digit each: `$f00` is red |
| `$o` | bold and wide |
| `$i` | italic |
| `$s` | shadow |
| `$w` / `$n` / `$m` | wide / narrow / normal spacing |
| `$t` | capitals |
| `$g` | back to the default colour |
| `$z` | reset everything |
| `$$` | a dollar sign |

- Letters of codes may be in capitals. **A**
- `$o` toggles: a second one turns it off. **V** 2026-12-27. The same for `$i` and `$s`: **A**
- After a nickname, always write `$z` and then your own style again. Otherwise the player's colours run into your text.
- To strip codes, remove in this order: links, `$$` kept aside, colours, then `$` and one letter. A nickname can end with a lone `$`, or with an unfinished colour. **V** 2026-12-27
- Names contain line breaks in rare cases: remove them. **V** 2026-12-27

### Links

`$l[http://…]text$l` opens a page, `$h[…]text$h` a ManiaLink, `$p[…]text$p` a ManiaLink with the player's login added. ([manialink]) Whether `$l` accepts an `https://` address was not recorded: `url` on an element did not, see [links](06-manialinks.md#links).

## Characters

- Never send a code point **above U+FFFF**: the server refuses the whole call. Emoji, and letters in "mathematical" styles, are all there. **V** 2026-12-29
- Remove control characters and U+FFFE, U+FFFF. **V** 2026-12-29
- Replace invalid UTF-8 before sending back a nickname. **V** 2026-12-27

### What the game can show

We displayed every code point up to U+FFFF in the game: **22,379 are visible, 34,886 show nothing**. **V** 2026-12-29

| Block | Visible | Note |
|---|---|---|
| Latin-1 and extended | 315 | up to U+0229, with holes |
| Greek | 86 | |
| Cyrillic | 230 | |
| Hebrew | 52 | |
| Devanagari | 104 | |
| Thai | 87 | |
| Hangul Jamo | 238 | |
| Korean syllables | 11,172 | all |
| Kana and CJK punctuation | 231 | |
| Ideographs | 9,376 + 272 | a few traditional ones are drawn as their simplified form |
| CJK small and vertical forms | 46 | |
| Full and half width | 163 | `Ａ`, `！`, half width kana |
| General punctuation | 6 | only `– ‘ ’ “ ” …` |

**Nothing at all** for: arrows, stars, hearts, box drawing, mathematical signs, currency block, dingbats, emoji, phonetic letters, combining accents of the Latin block, Arabic, Georgian, Armenian.

Consequences:

- `★`, `►`, `♥`, `→`, `•`, `✓` are out. Use an icon quad, or plain text.
- The digits of Bengali, Gurmukhi, Gujarati, Oriya, Tamil and Lao display as plain 0 to 9.
- Marks of Thai, Hebrew and Devanagari can sit above a Latin letter: players use them as decorations.
- Two typefaces are mixed: Latin letters and full width letters do not match.

### Lengths

- Server name: 75 bytes with codes, see [chapter 2](02-server.md#the-server-list).
- Width depends on the letters and on `$o`, `$w`. There is no method to measure a text: give the label enough room or accept that it is squeezed.

## Times

The game shows `m:ss.hh`, hundredths **cut, not rounded**. All times in the interfaces are integers in milliseconds, and the thousandth is always 0 on TMF. ([xaseco]) **V** 2026-12-27

<!-- links -->
[manialink]: https://laurawebdev.github.io/TMF_ManiaLink_Documentation/
[xaseco]: https://github.com/esfomeado/xaseco-php8
