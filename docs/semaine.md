# Circuit de la semaine

Un circuit est mis en avant du lundi au dimanche soir. *(0.3)*

- Seuls les temps faits pendant la semaine comptent.
- Le choix se fait au hasard parmi ceux qui n'ont pas servi depuis vingt semaines, sauf si un MasterAdmin en choisit un.
- Le dimanche soir, le gagnant est annoncé. Il porte le titre « Weekly Winner » toute la semaine suivante, à son arrivée et dans `/players`.

## La fenêtre

`/week` a trois onglets : la semaine en cours (« This week »), les gagnants (« Winners ») et le classement cumulé (« Leaderboard »). « Play it » met le circuit dans la file.

## Choisir le circuit

| Commande | Effet |
|---|---|
| `/nextweek 12` | Le numéro 12 sera celui de la semaine prochaine |
| `/thisweek 12` | Remplace celui de cette semaine |
| `/nextweek auto`, `/thisweek auto` | Revient au hasard *(0.10)*. `on` marche aussi *(0.14)* |
| `/thisweek off` | Plus de circuit de la semaine *(0.11)* |

Après `/thisweek off`, rien ne s'affiche et aucun circuit n'est choisi, même après une relance ou la semaine suivante. Il revient avec `/thisweek` suivi d'un numéro ou de `auto`, ou lundi prochain avec `/nextweek`. *(0.11)*

Ces deux commandes existent aussi dans [Discord](discord.md), pour le propriétaire du bot. *(0.6)*

## Prix en coppers

Facultatif. `weekly_prizes` donne des coppers aux premiers de la semaine. Le compte du serveur de jeu paie, frais compris. Les MasterAdmins ne reçoivent rien. Un prix n'est payé qu'une fois, et `weekly_limit` fixe le maximum pour une semaine.

## Sans circuit de la semaine

Avec `weekly_track = false`, le serveur n'en montre aucune trace : ni commandes, ni titre. *(0.8)*
