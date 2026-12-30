# 11. Other services

## ManiaKarma

Votes on tracks, shared by all servers. Each player gives a track one of six marks. The address `worldwide.mania-karma.com` still answers. **V** 2026-12-27. Other services speak the same protocol.

HTTP GET, answers in XML with a `status` of 200 when it worked. ([trakman]) **V** 2026-12-27

**1. Register**

```
http://worldwide.mania-karma.com/api/tmforever-trackmania-v4.php
  ?Action=Auth&login=SERVER&name=BASE64&game=TmForever&zone=World|France&nation=FRA
```

`name` is the server's name in base64. The answer holds `authcode` and `api_url`: use that address for what follows. **This call registers the server**, it is not a harmless test. Check that `api_url` belongs to the same site before following it.

**2. Read**: `?Action=Get&login&authcode&uid&map=BASE64&author&env&player=login1|login2`

Returns the overall mark (`karma`, 0 to 100), the number of each vote, and the votes of the players asked for.

**3. Vote**: `?Action=Vote&login&authcode&uid&map=BASE64&author&atime&ascore&nblaps&nbchecks&mood&env&tmx&votes=login1=3|login2=-1`

| Vote | 3 | 2 | 1 | -1 | -2 | -3 |
|---|---|---|---|---|---|---|
| Name | fantastic | beautiful | good | bad | poor | waste |
| Usually typed | `+++` | `++` | `+` | `-` | `--` | `---` |

- `atime` is the author's time, `ascore` is 0 outside Stunts, `tmx` may be empty.
- A vote can be changed, **not removed**.
- Send only the last vote of each player. Trakman groups them for the end of the track. ([trakman])
- After a refusal, forget the code and register again after a pause.

([trakman], [karmaplugin]) **V** 2026-12-27

## TMX, now TMNF-X

The site where tracks are published, with their replays: `https://tmnf.exchange`. Its API is public. A general page exists for the whole family of sites. ([tmxapi]) What follows was used on real tracks: **V** 2026-12-27 to 2026-12-29

| Request | Returns |
|---|---|
| `/api/tracks?fields=TrackId,TrackName,UId,AuthorTime,Difficulty,Tags,Awards,UpdatedAt,UploadedAt&uid=UID` | the track with this uid. `&id=N` also works |
| `/api/replays?trackId=N&best=1&count=100&fields=ReplayId,ReplayTime,User.Name,ReplayAt,Position,TrackAt` | the best replay of each user |
| `/trackgbx/N` | the track file. Hidden tracks too, when the number is known |
| `/recordgbx/N` | the replay file, N is a ReplayId |

- Lists come as `{"More": false, "Results": […]}`. If `More` is true, there is another page.
- `fields` is required, and names are case sensitive (**A** for the case).
- **A TMX user name is not a game login.** To know who drove, read the login in the replay file, [chapter 8](08-gbx.md#replays).
- **The list also has replays of older versions of the track.** With `best=1`, one user has one replay, but it is an old one when they have none on the current version. They come after the others, whatever their time, and their `TrackAt` is not the `UpdatedAt` of the track. Most often the uid in the file is another one, but not always: a track can be updated and keep its uid, and the time is then a true one (track 2754231). Only the file tells for sure. **V** 2026-12-30, on 7 tracks that changed after their upload
- `UploadedAt` is the day a track came out, `UpdatedAt` its last change: 2021-06-25 and 2026-03-15 for track 8869022. Both have no time zone. **V** 2026-12-30, on one track
- Wait 2 s or more between requests, keep the answers. A listing takes about 2 s.
- A downloaded file can be anything: check the header, the uid and the environment before giving it to the server.
- The track number is stable, the uid is what the game server knows. Keep both.

## Others, seen in source code

Not tried by us.

- **Ultimania**: records for Stunts, `http://ultimania5.askuri.de/api/v5`. ([trakman])
- **Freezone**: a network of servers with common rules. Servers report every hour with a password. The server name gets the word Freezone in front, cut at 75. ([trakman])
- **Player pages of Nadeo**: community code, server accounts. ([hub]) How to create a server account: [chapter 0](00-create-a-server.md#2-create-the-server-account).

## Behaving well

These are free services run by one or two people.

1. Ask only when a player is there to see the answer, once per track change.
2. Keep what you got, with its date. An old list is better than an empty panel.
3. After a failure wait longer each time. After a clear refusal, stop.
4. Never go around a block, a login page or a `robots.txt`: write to the owner.
5. Send only true results, and only what the service asks for.
6. Set a timeout and a size limit on every answer, and never wait for one in the loop that serves the game.
7. Remove codes `$…` and strange characters before showing a text from the web in the game.

<!-- links -->
[hub]: https://www.gamers.org/tmf/
[trakman]: https://github.com/lythx/trakman
[karmaplugin]: https://plugins.xaseco.org/
[tmxapi]: https://api2.mania.exchange/
