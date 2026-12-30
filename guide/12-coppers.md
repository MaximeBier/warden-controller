# 12. Coppers

Coppers are the game's play money. Only **United** accounts have them; a Nations account can neither give nor receive. `OnlineRights` tells which is which, see [chapter 4](04-callbacks-players.md#player-state). ([methods], [xaseco])

> None of this was tried by us with real payments. It comes from the documentation and from XAseco.

| Method | Effect |
|---|---|
| `GetServerCoppers()` | balance of the server's account |
| `SendBill(from, amount, label, to)` | asks a player to pay. An empty `to` means the server. Returns a BillId |
| `Pay(to, amount, label)` | pays from the server's account. Returns a BillId |
| `GetBillState(billId)` | State, StateName, TransactionId |

The callback `BillUpdated(BillId, State, StateName, TransactionId)` follows each step: `CreatingTransaction`, `Issued`, `ValidatingPayement` (sic), then `Payed`, `Refused` or `Error`. ([methods], [callbacks])

- Compare **StateName**, the numbers are not documented.
- Creating a transaction may cost coppers to the server, even to ask for a donation. ([methods]) XAseco tells to send the first ones to the login of the server with the messages of the game, from a United account: otherwise the first donation fails. ([xaseco])
- Whether a refused bill costs something too is not known.
- A server can have a United account and no coppers at all: a new one has none. **V** 2026-12-30
- XAseco counts the cost of a payment as 2 + 5 % of the amount, and refuses to pay if the balance would not cover it. ([xaseco])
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
