# Circuit de la semaine

Un circuit est mis en avant du lundi au dimanche soir. *(0.3)*

- Seuls les temps faits pendant la semaine comptent.
- Le choix se fait au hasard parmi ceux qui n'ont pas servi depuis vingt semaines, sauf si un MasterAdmin en choisit un.
- Le dimanche à minuit, à l'heure de la machine de Warden, le gagnant est annoncé. Il porte le titre « Weekly Winner » à son arrivée et dans `/players`, jusqu'à ce qu'un autre gagne. Après une semaine sans aucun temps, il le garde. *(0.42)*
- À temps égal, le premier qui l'a fait est devant.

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

Facultatif. `weekly_prizes` donne des coppers aux premiers de la semaine, une ou deux minutes après sa fin. Sans ce réglage, rien n'est payé.

- Le compte du serveur de jeu paie, frais compris : 5 % et 2 coppers par prix. Pour 1500 et 500, il lui faut 2104 coppers.
- Un MasterAdmin garde sa place et son titre, mais ne reçoit rien, et son prix ne va à personne d'autre. Les Moderators et les Friends reçoivent le leur.
- Une semaine sans aucun temps n'a pas de prix.
- `weekly_limit` fixe le maximum pour une semaine, sans les frais.
- Un prix n'est envoyé qu'une fois. Warden l'écrit dans sa base avant de le demander au jeu, et ne recommence jamais.

### Quand un prix n'est pas payé

*(0.42)* Warden lit le solde du serveur juste avant chaque prix. S'il ne suffit pas pour ce prix et ses frais, ou si le jeu refuse, rien ne part et Warden n'essaie plus : c'est à payer à la main, par la messagerie du jeu. Si la réponse du jeu se perd, le prix est peut-être parti : demander au joueur avant de payer.

L'alerte dit qui payer, combien et pourquoi. Les joueurs ne la voient pas. Elle est :

- dans le salon `logs` de [Discord](discord.md), où elle appelle le propriétaire ;
- en haut du [tableau de bord](tableau-de-bord.md), jusqu'à ce que quelqu'un presse « Paid » ;
- dans le jeu, pour les MasterAdmins, tout de suite et à leur arrivée. `/prizes` donne la liste ;
- dans `/logs` et dans le journal de Warden.

Après avoir remis une ancienne copie de la base, Warden ne sait plus ce qu'il a payé depuis. Retirer `weekly_prizes` avant de le relancer si une semaine s'est terminée entre-temps.

## Sans circuit de la semaine

Avec `weekly_track = false`, le serveur n'en montre aucune trace : ni commandes, ni titre. *(0.8)*
