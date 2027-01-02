# Circuit de la semaine

Un circuit est mis en avant du lundi au dimanche soir. *(0.3)*

- Seuls les temps faits pendant la semaine comptent.
- Le choix se fait au hasard parmi ceux qui n'ont pas servi depuis vingt semaines, sauf si un MasterAdmin en choisit un.
- Le dimanche à minuit, à l'heure de la machine de Warden, le gagnant est annoncé. Il porte le titre « Weekly Winner » à son arrivée et dans `/players`, jusqu'à ce qu'un autre gagne. Après une semaine sans aucun temps, il le garde. *(0.42)*
- À temps égal, le premier qui l'a fait est devant.

## La fenêtre

`/week` a trois onglets : la semaine en cours (« This week »), les gagnants (« Winners ») et le classement cumulé (« Leaderboard »). « Juke » met le circuit dans la file, comme `/juke` *(« Play it » avant la 0.47)*. Les prix en coppers y sont montrés même quand personne n'a encore de temps. *(0.46)*

## À l'écran

*(0.46)* Le panneau Track of the Week montre le nom du circuit, le temps qui reste et le prix du premier. Un clic ouvre `/week`. Il est sous Server switch, et se déplace, se ferme avec sa croix ou se cache en roulant comme les autres : voir [Écran et thèmes](ecran.md). `/w week` le remet.

La fenêtre de bienvenue commence aussi par le circuit de la semaine, avec le prix du premier s'il y en a un.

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

- Le compte du serveur de jeu paie. Le jeu prend ses frais après coup, sans doute 5 % et 2 coppers par prix : pour 1500 et 500, il lui faut 2104 coppers. Le deuxième prix compte les frais du premier que le jeu n'a pas encore pris *(0.45)*.
- Un MasterAdmin garde sa place et son titre, mais ne reçoit rien, et son prix ne va à personne d'autre. Les Moderators et les Friends reçoivent le leur.
- Une semaine sans aucun temps n'a pas de prix.
- `weekly_limit` fixe le maximum pour une semaine, sans les frais. Un MasterAdmin peut le dépasser pour [une seule semaine](#changer-les-prix-dune-seule-semaine) *(0.57)*.
- Un prix n'est envoyé qu'une fois. Warden l'écrit dans sa base avant de le demander au jeu, et ne recommence jamais.

### Changer les prix d'une seule semaine

*(0.57)* `/weekprizes` fixe d'autres prix pour la semaine en cours ou pour la prochaine. Ceux de `weekly_prizes` reviennent ensuite tout seuls. La commande est réservée aux MasterAdmins et ne marche que dans le jeu.

| Commande | Effet |
|---|---|
| `/weekprizes` | Montre les prix de cette semaine et de la prochaine, avec un bouton pour les changer |
| `/weekprizes this 3000 1000` | 3000 et 1000 coppers pour cette semaine |
| `/weekprizes next 3000 1000` | Pareil pour la semaine prochaine |
| `/weekprizes next usual` | Revient aux prix habituels. Marche aussi avec `this` |

Une place sans montant n'a pas de prix : `/weekprizes next 3000` ne paie que le premier.

Une fenêtre montre d'abord les prix, les frais possibles et le solde du serveur. Elle prévient si :

- le solde ne suffit pas. Pour la semaine prochaine, les prix de cette semaine sont comptés d'abord ;
- le total dépasse `weekly_limit`. Accepter relève ce maximum pour cette semaine-là, et pour elle seule ;
- l'annonce de la semaine est déjà partie sur Discord. Elle garde les anciens prix.

Rien ne change sans le bouton « Change », et la commande n'envoie aucun copper : les prix partent à la fin de leur semaine, comme d'habitude. Le panneau, `/week`, la fenêtre de bienvenue et l'annonce sur Discord montrent toujours les prix de la semaine en cours.

### Quand un prix n'est pas payé

*(0.42)* Warden lit le solde du serveur juste avant chaque prix. S'il ne suffit pas pour ce prix et ses frais, ou si le jeu refuse, rien ne part et Warden n'essaie plus : c'est à payer à la main, par la messagerie du jeu ou avec [`/pay`](#payer-un-joueur). Si la réponse du jeu se perd, le prix est peut-être parti : demander au joueur avant de payer.

L'alerte dit qui payer, combien et pourquoi. Les joueurs ne la voient pas. Elle est :

- dans le salon `logs` de [Discord](discord.md), où elle appelle le propriétaire ;
- en haut du [tableau de bord](tableau-de-bord.md), jusqu'à ce que quelqu'un presse « Paid » ;
- dans le jeu, pour les MasterAdmins, tout de suite et à leur arrivée. `/prizes` donne la liste ;
- dans `/logs` et dans le journal de Warden.

Après avoir remis une ancienne copie de la base, Warden ne sait plus ce qu'il a payé depuis. Retirer `weekly_prizes` avant de le relancer si une semaine s'est terminée entre-temps.

### Payer un joueur

*(0.43)* `/pay <login> <coppers>` envoie des coppers du compte du serveur à un joueur, présent ou non. La commande est réservée aux MasterAdmins et ne marche que dans le jeu, ni depuis le tableau de bord ni depuis Discord. Dans `/prizes`, le bouton « Pay » fait la même chose pour un prix, qui quitte la liste une fois payé.

Une fenêtre montre d'abord le joueur, le montant, les frais possibles et le solde du serveur avant et après. Elle prévient si :

- personne n'est jamais venu avec ce login ;
- il ne reste plus assez pour les prix de la semaine ;
- ce prix a peut-être déjà été payé.

Rien ne part sans le bouton « Pay », et il ne compte qu'une fois. Warden relit alors le solde, écrit le paiement dans sa base, puis l'envoie. À la fin, il dit que c'est payé.

Le jeu prend ses frais sur le compte du serveur plus tard, dans la demi-heure. Warden relit donc le solde toutes les dix minutes, pendant une heure au plus, et dit les frais une fois qu'il les a vus : à celui qui a payé, dans `/logs` et dans son journal. Les paiements faits entre-temps sont comptés ensemble, et un don reçu au même moment empêche de savoir. *(0.45)* Pour 50 coppers, le 30 décembre 2026, le joueur en a reçu 50 et le serveur en a perdu 55.

Rien ne part non plus si le solde ne couvre pas le montant et les frais estimés, ou si le joueur est présent avec un compte Nations, qui ne peut pas recevoir de coppers.

Si la réponse du jeu se perd, Warden ne recommence pas : il prévient le propriétaire comme pour un prix. Demander au joueur avant de payer de nouveau.

## Sans circuit de la semaine

Avec `weekly_track = false`, le serveur n'en montre aucune trace : ni commandes, ni titre, ni panneau. *(0.8)*
