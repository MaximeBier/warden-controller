# 6. ManiaLinks

A ManiaLink is an XML page the game draws. Forever ManiaLinks are **not** those of ManiaPlanet or Trackmania 2020: no script, no `pos`/`z-index` style, no events beyond a click. Most results of a web search are about the newer games. The best TMF reference is the [community documentation][manialink].

```xml
<manialinks>
  <manialink id="12">
    <frame posn="40 20 0">
      <quad posn="0 0 0" sizen="20 6" style="Bgs1InRace" substyle="BgWindow1"/>
      <label posn="1 -1 0.2" sizen="18 2" textsize="2" text="$oHello"/>
      <label posn="1 -3.5 0.2" sizen="18 2" text="Close" action="101"/>
    </frame>
  </manialink>
</manialinks>
```

## Pages and slots

- The `id` of a `<manialink>` is a slot. Sending the same id again replaces that slot only. Several slots live side by side. **V** 2026-12-27
- To remove one: `<manialink id="12"></manialink>`. **V** 2026-12-27. `SendHideManialinkPage` removes everything. ([methods])
- One call can carry several `<manialink>` inside `<manialinks>`. ([manialink], [xaseco])
- Pages do not animate or refresh. A clock is a page sent every second, which works well. **V** 2026-12-29. Pages stacked in advance with different timeouts overlapped each other. **V** 2026-12-29
- The page survives a track change until you replace it. **A**
- **It also survives a change of server.** A player who went from one server to another kept a clock of the first one on the screen, frozen, since the second one never used that slot. **V** 2026-12-30. So when somebody arrives, empty each slot of yours that you do not fill. Send this after your panels, and those that both servers show do not blink. **A**
- Keep a panel under about 10 KB. Pages of 30 KB display, but each one is sent to each player. **V** 2026-12-28

## Coordinates

| | Modern | Old |
|---|---|---|
| Attributes | `posn`, `sizen` | `pos`, `size` |
| x | -64 left to 64 right | 1 left to -1 right |
| y | 48 top to -48 bottom | 0.75 top to -0.75 bottom |
| z | higher is nearer to the viewer | **lower** is nearer |

([manialink]) One old unit is 64 modern units. XAseco's windows use the old system. Always write the modern one.

- The centre is 0 0. The page is stretched to the window: on a wide screen, a square becomes a rectangle, and text widens. **V** 2026-12-27
- `halign` and `valign` choose which point of the element `posn` describes. Default: left and top. ([manialink])
- A `<frame>` moves everything inside it. `scale` on a frame or an element multiplies its size. **V** 2026-12-29
- There is no clipping, no scrolling: a long list needs pages. ([manialink])

### Depth

Range -32 to 32. ([manialink]) Two layers need a real gap: text placed 0.02 or 0.05 **behind** a background stayed visible through it, and was hidden at 0.08. Use 0.1 or more. **V** 2026-12-29

## Elements

| Element | Use | In a page sent by a server |
|---|---|---|
| `quad` | background, icon, picture | yes. **V** |
| `label` | text | yes. **V** |
| `frame` | group | yes. **V** |
| `format` | default text style for what follows | yes. ([xaseco]) |
| `music`, `audio`, `video` | sound `.ogg` `.mux`, film `.bik` | **A** |
| `entry`, `fileentry` | text field, file | no use: the value only goes to a web address. **A** |
| `include`, `redirect`, `timeout` | web pages | no use |

Attributes: [community documentation][manialink]. Warning from it: `fileentry` without `folder` crashes the game.

**There is no text input.** Ask the player to type in the chat after a `/`, which other players do not see. **V** 2026-12-27

### quad

- `style` + `substyle`: pictures of the game. Both are required. ([manialink])
- `bgcolor="RGBA"`: one hex digit each, so 16 levels of transparency. ([manialink]) **V** 2026-12-29
- `image` and `imagefocus`: `.png`, `.jpg`, `.tga`, `.dds`. ([manialink]) From a server page, only plain **`http://`** addresses loaded, never `https://`. **V** 2026-12-28

Pictures:

- The game keeps them in cache by address. To change one, change its address: a version number in the folder name. **V** 2026-12-28
- A picture that arrives after the page was drawn does not appear. Send the page again a few seconds later, for example at 10 and 40 s. **V** 2026-12-29
- To load in advance, put them as tiny quads on an earlier page. **V** 2026-12-29
- They look blurry when the player's texture quality is low. ([manialink])

### label

- `text`, `textsize`, `textcolor`, `style`, `autonewline`. ([manialink]) A text wider than `sizen` is **squeezed**, not cut. **V** 2026-12-27
- Without a `textsize`, nor a `format` before it in the same page, a text is larger than with `textsize="1"`. **V** 2026-12-30
- `textsize="1"` is about 1.6 units high. **V** 2026-12-27, measured on screenshots
- Some styles are bold already, `TextTitle2` for example. `$o` there makes the text thin. **V** 2026-12-27
- The text is an XML attribute: escape `& < > "`.

## Clicks

- `action="N"` on a quad or label sends `PlayerManialinkPageAnswer` with N. **An integer, nothing else.** ([callbacks]) Keep a table from number to meaning, for each player. Numbers may be negative. ([xaseco])
- 0 is a valid answer. ([callbacks]) XAseco uses 0 for "close" and -1 for "do nothing". ([xaseco])
- `actionkey="1"`, `"2"` or `"3"` binds F5, F6 or F7 to the element. Those three keys only. To catch a key without showing anything, place the quad off screen, at 70 70. **V** 2026-12-27
- Give each window its own numbers, or a click on an old page triggers the new one's button. **A**

What lights up under the mouse: **V** 2026-12-27 to 2026-12-29

| Element | Lights up | Click |
|---|---|---|
| quad with `style` | yes | works |
| quad with `bgcolor` | no | works |
| label with `focusareacolor1` and `focusareacolor2` | yes, with your two colours | works |

The most reliable button is a label on top of the drawing, with a text of one space and the two focus colours.

### Links

- `url="http://…"` opens the browser. It worked from a window with `http://` only, not `https://`. **V** 2026-12-29
- `manialink="tmtp://#join=LOGIN"` sends the player to another server. It worked on a label, not on a styled button itself. **V** 2026-12-29
- `manialink="tmtp://#addfavourite=LOGIN"` adds a server to the favourites, but **the game leaves the server** and goes back to its menu. **V** 2026-12-30. Do not offer it during a race without saying so.
- XAseco plugins and Trakman open the ManiaLink `addfavorite?action=add&server=…&name=…&zone=…` instead ([trakman]). It is a page of a third party, in the browser of the game, that asks for a confirmation. It also receives the login of the player. **V** 2026-12-30
- `manialink="http://…"` on a file that holds `<maniacode noconfirmation="1"><add_favourite><login>LOGIN</login></add_favourite></maniacode>` adds the server and the player stays on it, but the browser of the game opens on an empty page, over the race. **V** 2026-12-30, one click.
- **Best left to the game**: its own menu, with Esc during a race, has a line for the favourites of the server. It reads "Remove server from favourite" once the server is there, which also tells whether a link worked. **V** 2026-12-30
- Neither `tmtp://` form works from the description of a server: see [chapter 2](02-server.md#the-server-list).
- Inside text, see [chapter 7](07-text.md#links).

## The game's own interface

`<custom_ui>` hides parts of it. It sits inside `<manialinks>`, next to a `<manialink>`: ([xaseco])

```xml
<manialinks><manialink id="0"><line></line></manialink>
<custom_ui><challenge_info visible="false"/><chat visible="true"/></custom_ui></manialinks>
```

| Part | What we saw |
|---|---|
| `challenge_info` | the box with the track name. Can be hidden. **V** 2026-12-27 |
| `chat` | can be hidden. **V** 2026-12-27. The player can write nothing meanwhile, and finds the messages that came once it is back. **V** 2026-12-31 |
| `net_infos` | no visible effect in a Time Attack race: Prev / Best stays (V 2026-12-27, sent values confirmed in the log). An earlier note said hidden, but that was the intent, not a check |
| `checkpoint_list` | the list of who passed a checkpoint first, between the time and the speed, says the configuration of Records-Eyepiece, a plugin of XAseco. No change seen on 2026-12-27, but the list only comes when several players pass the same checkpoint. To be seen in the game (**A**) |
| `notice`, `round_scores` | no visible change in Time Attack. **V** 2026-12-27. Probably useful in Rounds (**A**) |
| `scoretable` | no change in race. XAseco uses it to hide the score table at the end. ([xaseco]) |
| `global` | present in XAseco and Trakman, not tried. ([xaseco], [trakman]) |

The box with the **previous and best times** (x 48.9 to 64, y 39.2 to 32.9) and the **rank** at the top left cannot be hidden by any of those tried, `global` aside. Build around them. **V** 2026-12-27

Zones the game uses during a race, in modern units: rank at top left (y 27 to 33), chat at bottom left up to x -10, with the line the player is writing on top of it (y -24.5 to -26.5, **V** 2026-12-30, on the same screen shape), time at bottom centre, speed at bottom right, cameras for spectators under y -33.7. **V** 2026-12-27, on one screen shape.

Left of the chat, the game has a button that enlarges it: x -63.7 to -62.4, y -36.1 to -37.6. The lines of the chat start at x -61.8. **V** 2026-12-30, measured on a picture of the same screen shape, with the chat at its usual size.

When somebody writes, the game shows their picture right above the chat for a moment: x -63.7 to -57.2, y -26.8 to -33.3. **V** 2026-12-30, measured on a picture of the same screen shape.

## Styles that work

Seen in game on Nations Forever: **V** 2026-12-27 to 2026-12-29

- Panels: `Bgs1InRace` with `NavButton` (light, with a border), `BgWindow1`, `BgTitle2`, `BgButtonSmall`; `BgsPlayerCard` with `BgCardSystem` (dark), `BgRacePlayerName` (light during a race)
- Icons: `Icons64x64_1`, `Icons128x128_1`, `Icons128x32_1`, `MedalsBig`, `BgRaceScore2`
- Text: `TextTitle2`, `TextTitle3`, `TextRaceChrono`, `TextRaceMessage`
- Button: `CardButtonMedium`, 25.4 × 3.3 units

Also used by XAseco for years: `BgWindow2`, `BgTitle3`, `TextCardSmallScores2`. ([xaseco])

Some substyles of ManiaPlanet lists do not exist here and draw nothing. `StarGold` is a grey disc, not a star. **V** 2026-12-29. Nations and United do not have the same colours. ([manialink]) There is no known complete list for Nations: test each one.

<!-- links -->
[callbacks]: https://www.gamers.org/tmf/docs/ListCallbacks.html
[manialink]: https://laurawebdev.github.io/TMF_ManiaLink_Documentation/
[xaseco]: https://github.com/esfomeado/xaseco-php8
[trakman]: https://github.com/lythx/trakman
[methods]: https://www.gamers.org/tmf/docs/ListMethods.html
