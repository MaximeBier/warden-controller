# Commandes

Toutes les commandes s'écrivent dans le chat. `/help` les montre dans le jeu, rangées par sujet : un clic en lance une et demande ce qu'il lui faut (joueur, circuit, texte).

- `<mot>` est obligatoire, `[mot]` est facultatif.
- Une commande inconnue ou mal écrite reçoit une réponse qui dit quoi écrire. *(0.10)*
- `/close` ferme la fenêtre ouverte. `/cps`, l'ancien nom de XAseco, renvoie vers `/compare`.

## Records

| Commande | Autres noms | Effet | Depuis |
|---|---|---|---|
| `/recs` | `/records` | Tous les records du circuit | 0.1 |
| `/rpgrecs` | | Records de tmrpg.com. « Replay » ouvre la course dans le navigateur *(0.15)* | 0.1 |
| `/dedirecs` | | Records de Dedimania | 0.1 |
| `/tmxrecs` | | Records de TMX | 0.1 |
| `/compare` | `/c`, `/ztrack` | Compare la course avec un record. Sans rien, ouvre la fenêtre de choix. Voir [la liste des choix](records.md#comparer-sa-course) | 0.1 |
| `/cptms` | | Temps à chaque checkpoint. Suivi de `rpg`, `dedi`, `local` ou `tmx`, puis d'un rang. `/cptms route 2` : une seule route *(0.37)* | 0.1 |
| `/sectms` | | Temps de chaque section | 0.1 |
| `/rpgcptms` | | Temps aux checkpoints des records RPG | 0.1 |
| `/rpgsectms` | | Temps de section des records RPG | 0.1 |
| `/dedicptms` | | Temps aux checkpoints des records Dedimania | 0.1 |
| `/dedisectms` | | Temps de section des records Dedimania | 0.1 |
| `/secrecs` | `/s`, `/mysecrecs` | Meilleur temps de chaque section, courses non finies comprises. `/s 5` : tous les joueurs sur la section 5. `/s ideal` : classement des temps idéaux *(0.10)*. `/s route 2` : une autre route *(0.29)*. `/s hidden` : ses temps cachés *(0.32)*. `/s messages off` ou `on` : ne plus lire les messages de secteurs, ou les relire *(0.39)* | 0.1 |
| `/best-cps` | `/bcp` | Meilleur temps à chaque checkpoint depuis le départ, courses non finies comprises. `/bcp 5` : tous les joueurs au checkpoint 5. `/bcp route 2` : une autre route. `/bcp hidden` : ses temps cachés. Voir [les explications](records.md#meilleur-passage-à-chaque-checkpoint-045) | 0.45 |

## Circuits

| Commande | Autres noms | Effet | Depuis |
|---|---|---|---|
| `/map` | `/track` | Fiche du circuit en cours | 0.1 |
| `/playtime` | | Depuis combien de temps le circuit en cours est joué | 0.27 |
| `/nextmap` | | Le prochain circuit : le premier de la file, sinon le suivant de la liste du serveur | 0.40 |
| `/list` | `/l`, `/maps` | Circuits du serveur. Accepte `nofin`, `finished`, `new`, `notcleared` *(0.51)*, des mots, et [d'autres filtres](circuits.md#la-liste-des-circuits) | 0.1 |
| `/juke` | `/j`, `/jukebox` | Met un circuit dans la file, par son numéro ou son nom. Sans rien, montre la file | 0.1 |
| `/drop` | | Retire son circuit de la file | 0.1 |
| `/skip` | | Lance un vote pour passer le circuit | 0.1 |
| `/extend` | `/extends` | Prolonge le circuit, à tout moment. Avec un rang, tout de suite. Sinon par un vote, aussi en spectateur *(0.11)*. Seulement si le serveur a une limite de temps | 0.10 |
| `/y` | `/yes` | Vote oui (touche `F5`) | 0.1 |
| `/n` | `/no` | Vote non (touche `F6`) | 0.1 |

## Karma

La note du circuit. La barre `/` est facultative : écrire `++` suffit.

| Commande | Autres noms | Effet | Depuis |
|---|---|---|---|
| `/karma` | | Karma du circuit. `details` : qui a voté quoi. `totals` : nombre de votes de chaque sorte. Un numéro de circuit peut suivre *(0.9)* | 0.1 |
| `/+++` | | Fantastic, 100 points | 0.1 |
| `/++` | | Beautiful, 80 points | 0.1 |
| `/+` | | Good, 60 points | 0.1 |
| `/-` | | Bad, 40 points | 0.1 |
| `/--` | | Poor, 20 points | 0.1 |
| `/---` | | Waste, 0 point | 0.1 |

## Joueurs

| Commande | Autres noms | Effet | Depuis |
|---|---|---|---|
| `/players` | | Joueurs présents, avec leur login et leur nombre de circuits validés *(0.51)* | 0.1 |
| `/pm` | | Message privé : `/pm <login> <message>` | 0.1 |
| `/reply` | `/r` | Répond au dernier message privé | 0.1 |
| `/donate` | | Donne des coppers au serveur, si le serveur l'accepte | 0.5 |
| `/topdons` | | Les 100 plus grands donateurs | 0.5 |
| `/afk` | | Écrit « Away From Keyboard! » dans le chat et passe en spectateur. On revient jouer quand on veut | 0.11 |
| `/chatlog` | | Derniers messages du chat public | 0.1 |

## Statistiques

| Commande | Autres noms | Effet | Depuis |
|---|---|---|---|
| `/stats` | `/laston` | Menu des statistiques, ou fiche d'un joueur | 0.1 |
| `/active` | | Joueurs les plus présents | 0.1 |
| `/avg` | `/rank` | Son rang moyen, ou celui d'un joueur | 0.2 |
| `/leaderboard` | `/lb`, `/top100` | Classement des joueurs : points, rang moyen, podiums, circuits finis ou circuits validés *(0.51)*, sur tmrpg.com ou sur les records du serveur. `/lb local average` ouvre tout de suite un onglet. `/top100` date de la 0.2 | 0.47 |
| `/cleared` | | Explique ce qu'est un [circuit validé](circuits.md#circuits-validés-051), et compte les siens | 0.51 |
| `/week` | | Circuit de la semaine. `winners` : gagnants. `leaderboard` : classement cumulé | 0.3 |
| `/topsums` | | Le même classement, par places dans les trois premiers. S'ouvre sur tmrpg.com *(0.47)*. `local` : sur les records du serveur | 0.1 |
| `/toprecs` | | Le même classement, par nombre de circuits finis. S'ouvre sur tmrpg.com *(0.47)*. `local` : sur les records du serveur | 0.1 |
| `/topplayed` | | Circuits les plus joués | 0.1 |
| `/played` | | Circuits qu'un joueur joue le plus | 0.1 |

## Réglages personnels

| Commande | Autres noms | Effet | Depuis |
|---|---|---|---|
| `/warden` | `/w` | Réglages de l'écran. Un mot mène droit à une partie, voir le tableau suivant | 0.1 |
| `/cplive` | | Montre ou cache le panneau Checkpoints Live | 0.10 |
| `/welcome` | | Fenêtre de bienvenue | 0.10 |
| `/discord` | | Donne le lien du Discord, celui du réglage `invite` | 0.26 |
| `/help` | `/menu` | Toutes les commandes | 0.1 |

| Mot après `/w` | Effet | Depuis |
|---|---|---|
| `edit` | Déplacer, agrandir, cacher ou ajouter des panneaux | 0.2 |
| `theme` | Liste des thèmes, ou un thème tout de suite : `/w theme smoke`. `style` marche aussi | 0.21 |
| `driving` | Cache tous les panneaux en roulant, ou les laisse. Voir [Écran et thèmes](ecran.md) | 0.41 |
| `chat` | Cache le chat en roulant, ou le laisse | 0.41 |
| `live` | Panneau Checkpoints Live | 0.1 |
| `gaps` | Panneau Gap History, en spectateur. `sectors`, son nom d'avant, marche aussi | 0.37 |
| `switch` | Panneau Server switch, qui mène aux autres serveurs | 0.36 |
| `week` | Panneau Track of the Week | 0.46 |
| `tiles` | Chiffres du serveur : visiteurs, circuits, joueurs, spectateurs, heure | 0.1 |
| `server` | Nom du serveur | 0.1 |
| `shortcuts` | Nom court de chaque commande. Seulement celles qu'on a le droit d'utiliser *(0.10)* | 0.1 |
| `reminders` | Active ou coupe le rappel du nom court après une commande | 0.7 |
| `f7` | Comme la touche `F7` | 0.1 |
| `reset` | Remet tous les panneaux à leur place | 0.2 |

## Administrer les circuits

Le mot `/admin` n'est pas nécessaire : `/kick` et `/admin kick` font la même chose. Seule exception : `/skip` seul est le vote ouvert à tous, `/admin skip` ou `/next` passe tout de suite. `/admin help`, ou `/ad`, montre à chacun ce qu'il a le droit de faire.

La colonne « Rang » donne le plus petit rang nécessaire. Les rangs au-dessus ont le même droit. Voir [Administration](administration.md).

| Commande | Autres noms | Effet | Rang | Depuis |
|---|---|---|---|---|
| `/next` | `/skip` | Passe le circuit sans vote | Friend | 0.1 |
| `/previous` | `/prev` | Revient au circuit précédent | Moderator | 0.1 |
| `/replay` | | Remet ce circuit en tête de la file. Rien ne redémarre tout de suite | Moderator | 0.1 |
| `/restart` | `/res` | Redémarre le circuit tout de suite | MasterAdmin | 0.1 |
| `/pass` | | Fait passer le vote en cours | Moderator | 0.1 |
| `/cancel` | `/can` | Annule le vote en cours | Moderator | 0.1 |
| `/clearqueue` | `/cjb` | Vide la file | Moderator | 0.1 |
| `/add` | | Ajoute un circuit de TMX : `/add <numéro TMX>`. Il entre dans la file | Moderator | 0.1 |
| `/remove` | | Retire un circuit du serveur, après confirmation. Les temps restent | Moderator | 0.1 |
| `/shuffle` | `/shufflemaps` | Mélange l'ordre des circuits, après confirmation. Voir [Mélanger](circuits.md#mélanger-les-circuits-048) | Moderator | 0.48 |
| `/nextweek` | | Choisit le prochain circuit de la semaine. `auto` : au hasard *(0.10)* | MasterAdmin | 0.3 |
| `/thisweek` | | Change celui de cette semaine. `auto` : au hasard *(0.10)*. `off` : plus de circuit de la semaine *(0.11)* | MasterAdmin | 0.3 |
| `/weekprizes` | | Change les [prix d'une seule semaine](semaine.md#changer-les-prix-dune-seule-semaine) : `/weekprizes next 3000 1000`, après confirmation. Sans rien après : les prix de cette semaine et de la prochaine | MasterAdmin | 0.57 |
| `/prizes` | | Liste les prix de la semaine à payer à la main. « Pay » les paie avec `/pay` *(0.43)*, « Paid » dit que c'est fait | MasterAdmin | 0.42 |
| `/pay` | | Envoie des coppers du compte du serveur : `/pay <login> <coppers>`, après confirmation. Voir [Payer un joueur](semaine.md#payer-un-joueur) | MasterAdmin | 0.43 |
| `/delsec` | | Cache le meilleur temps d'une section. Peut être rendu | Moderator | 0.1 |
| `/delrec` | | Supprime un record local, et tous les temps de ce joueur sur ce circuit | MasterAdmin | 0.1 |

## Administrer les joueurs

| Commande | Autres noms | Effet | Rang | Depuis |
|---|---|---|---|---|
| `/warn` | | Avertit un joueur, dans une fenêtre | Moderator | 0.1 |
| `/kick` | | Renvoie un joueur, avec une raison facultative | Moderator | 0.1 |
| `/mute` | | Rend un joueur muet | Moderator | 0.1 |
| `/unmute` | | Lui rend la parole | Moderator | 0.1 |
| `/ban` | | Interdit l'entrée : `/ban <login> [heures ou forever] [raison]` | Moderator | 0.1 |
| `/unban` | | Lève l'interdiction | Moderator | 0.1 |
| `/bans` | | Joueurs interdits | Moderator | 0.1 |
| `/ranks` | `/friends` | Amis et modérateurs | Moderator | 0.1 |
| `/friend` | | Donne le rang Friend | MasterAdmin | 0.1 |
| `/unfriend` | | Le retire | MasterAdmin | 0.1 |
| `/mod` | | Donne le rang Moderator | MasterAdmin | 0.1 |
| `/unmod` | | Le retire | MasterAdmin | 0.1 |
| `/link` | | Relie un autre compte au compte principal du même joueur : `/link <login> <login principal>`. Voir [Administration](administration.md#comptes-dun-même-joueur-050) | MasterAdmin | 0.50 |
| `/unlink` | | Sépare un compte relié | MasterAdmin | 0.50 |
| `/accounts` | | Comptes reliés, avec un bouton pour les séparer. `/accounts check` *(0.51)* : ceux qui sont peut-être au même joueur, avec un bouton pour les relier | MasterAdmin | 0.50 |

## Administrer le serveur

| Commande | Autres noms | Effet | Rang | Depuis |
|---|---|---|---|---|
| `/name` | | Nom du serveur | MasterAdmin | 0.1 |
| `/comment` | | Description du serveur | MasterAdmin | 0.1 |
| `/password` | | Mot de passe des joueurs. Vide : aucun | MasterAdmin | 0.1 |
| `/specpassword` | | Mot de passe des spectateurs. Vide : aucun | MasterAdmin | 0.1 |
| `/maxplayers` | | Nombre de places pour les joueurs | MasterAdmin | 0.1 |
| `/maxspecs` | | Nombre de places pour les spectateurs | MasterAdmin | 0.1 |
| `/timeleft` | | Temps qui reste sur ce circuit seulement : `45` (minutes), `1h30`, `90s`. Sans rien, le donne | Moderator | 0.13 |
| `/names` | | Durée de chaque nom quand le réglage `names` en donne plusieurs : `/names 20`. `off` : le nom ne change plus. Sans rien : l'état actuel. Vaut pour tous les serveurs | MasterAdmin | 0.26 |
| `/timelimit` | | Durée de tous les circuits en minutes, puis minutes ajoutées par `/extend` : `/timelimit 180 60`. `0` : pas de fin | MasterAdmin | 0.11 |
| `/relaunch` | | Relance Warden, pas le jeu. S'écrit aussi `/w relaunch` | MasterAdmin | 0.1 |
| `/buttons` | | Boutons sous le chat | MasterAdmin | 0.1 |
| `/mode` | | Mode de jeu : Time Attack, Rounds ou Cup | MasterAdmin | 0.2 |
| `/endround` | `/er` | Termine la manche | MasterAdmin | 0.2 |
| `/chars` | | Essaie les caractères que le jeu sait afficher | MasterAdmin | 0.2 |
| `/image` | | Vérifie que son jeu affiche une image, donnée par son adresse `http://` | MasterAdmin | 0.3 |
| `/logs` | | Journal des 30 derniers jours, avec filtres | MasterAdmin | 0.1 |
