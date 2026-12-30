# 12. Coppers

Coppers are the game's play money. Only **United** accounts have them; a Nations account can neither give nor receive. `OnlineRights` tells which is which, see [chapter 4](04-callbacks-players.md#player-state). ([methods], [xaseco])

> We tried a bill refused, a bill paid and a gift by message, once each, and `Pay` twice. The rest comes from the documentation and from XAseco.

| Method | Effect |
|---|---|
| `GetServerCoppers()` | balance of the server's account |
| `SendBill(from, amount, label, to)` | asks a player to pay. An empty `to` means the server. Returns a BillId |
| `Pay(to, amount, label)` | pays from the server's account. Returns a BillId |
| `GetBillState(billId)` | State, StateName, TransactionId |

The callback `BillUpdated(BillId, State, StateName, TransactionId)` follows each step: `CreatingTransaction`, `Issued`, `ValidatingPayement` (sic), then `Payed`, `Refused` or `Error`. ([methods], [callbacks])

- Compare **StateName**, the numbers are not documented.
- Creating a transaction may cost coppers to the server, even to ask for a donation. ([methods]) XAseco tells to send the first ones to the login of the server with the messages of the game, from a United account: otherwise the first donation fails. ([xaseco])
- A bill of 20 coppers that the player **refused** cost nothing to the server. **V** 2026-12-30
- A bill of 20 coppers that the player **paid** gave 18 to the server: the fee comes out of what it receives. We did not see what the player was charged. **V** 2026-12-30
- Both ended with `Refused` and `Payed`, read with `GetBillState` two seconds after `SendBill`: the server had 101 coppers then. Whether an account without any can send a bill is not known. **V** 2026-12-30
- With the messages of the game, the sender pays the fee on top: 107 coppers for a gift of 100, and the server received 100. **V** 2026-12-30
- A `Pay` of 50 coppers took exactly 50 from the server, the player received exactly 50, and it was `Payed` within two seconds. **V** 2026-12-30
- The fee of `Pay` probably comes **later**, from the account of the server: after a second `Pay` of 50, the balance was 93 right after, and 88 some time later, with no other payment known. These 5 are what XAseco counts. So `GetServerCoppers` right after `Payed` does not tell the fee. Seen once, not proven. **V** 2026-12-30
- A server can have a United account and no coppers at all: a new one has none. **V** 2026-12-30
- XAseco counts the cost of a payment as 2 + 5 % of the amount, and refuses to pay if the balance would not cover it. ([xaseco]) Keep this margin.
- The player sees a window of the game with the label, and accepts or refuses. **A**

## Doing it safely

1. Write the BillId, the login and the amount to disk **before** waiting for the answer.
2. After a restart, ask `GetBillState` for the bills still open. It says neither who pays nor how much, and the numbers surely start again with the game server (**A**). So first compare with `Uptime` of `GetNetworkStats`, the seconds since the game server started (**V** 2026-12-30): an older bill is lost.
3. **Never send a payment again because the result is unclear.** Leave it to a person.
4. Thank a player only on `Payed`.

<!-- links -->
[methods]: https://www.gamers.org/tmf/docs/ListMethods.html
[callbacks]: https://www.gamers.org/tmf/docs/ListCallbacks.html
[xaseco]: https://github.com/esfomeado/xaseco-php8
