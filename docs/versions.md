# Versions

En service sur les serveurs Warden : **0.57.0**.

La colonne « Base » donne le numéro du format de la base. Tant qu'il ne change pas, revenir à la version d'avant ne demande que de remettre le programme.

| Version | Base | À faire dans `warden.toml` |
|---|---|---|
| 0.57.0 | 33 | Rien |
| 0.56.0 | 33 | Rien |
| 0.55.0 | 33 | Rien |
| 0.54.0 | 33 | Rien. `announce_week = false` dans `[discord]` éteint l'annonce du circuit de la semaine |
| 0.53.0 | 33 | `top_pages` dans `[tmrpg]`, avec l'accord du site, facultatif |
| 0.52.0 | 33 | `player_pages` dans `[tmrpg]`, avec l'accord du site, facultatif |
| 0.51.0 | 32 | `chat_prefix`, facultatif, montre maintenant le nombre de circuits validés. Le service doit avoir la ligne `ExecStopPost` de `deploy/warden.service` |
| 0.50.0 | 31 | `track_of_the_week` dans `[discord]`, facultatif |
| 0.49.0 | 29 | Rien |
| 0.48.0 | 29 | Rien |
| 0.47.0 | 29 | `members_write` dans `[discord]`, facultatif |
| 0.46.0 | 28 | Rien |
| 0.45.0 | 28 | `send_during_map` et `tell_players` dans `[servers.dedimania]`, facultatifs |
| 0.44.0 | 27 | Rien |
| 0.43.0 | 27 | Rien |
| 0.42.0 | 27 | `weekly_prizes`, pour payer les gagnants de la semaine, et `comment`, pour la description du serveur, facultatifs |
| 0.41.0 | 27 | Rien |
| 0.40.0 | 27 | Rien |
| 0.39.0 | 27 | `fill_replays` dans `[tmrpg]`, avec l'accord du site, et `pause_at_finish` dans `[sections]`, facultatifs |
| 0.38.0 | 26 | Rien |
| 0.37.0 | 25 | Rien. `favourite_link` peut être retiré |
| 0.36.0 | 24 | `donations`, facultatif, pour accepter les dons |
| 0.35.0 | 23 | Rien |
| 0.34.0 | 22 | Rien |
| 0.33.0 | 22 | Rien |
| 0.32.0 | 21 | `warn` et `warn_first` dans `[sections]`, `refresh_ranks` dans `[tmrpg]`, facultatifs |
| 0.31.0 | 20 | `pause_at_end` dans `[sections]`, facultatif |
| 0.30.0 | 20 | Rien |
| 0.29.0 | 20 | `icon` dans `[discord]`, `favourite_link`, et `routes` et `pause` dans `[sections]`, facultatifs |
| 0.28.0 | 19 | Rien |
| 0.27.0 | 19 | Rien. `tell_names` peut être retiré |
| 0.26.0 | 19 | `invite` dans `[discord]` et `tell_names`, facultatifs |
| 0.25.0 | 19 | `names`, `name_minutes` et `plain_name`, facultatifs. Le fichier `characters.json`, à côté de la base, est facultatif aussi |
| 0.24.0 | 19 | Rien |
| 0.23.0 | 19 | Rien |
| 0.22.0 | 19 | Rien |
| 0.21.0 | 19 | `join_servers`, pour un serveur de membres |
| 0.20.0 | 19 | Rien |
| 0.18.0 | 19 | Rien |
| 0.17.0 | 18 | `replays` dans `[tmrpg]` et `ranking` dans `[[servers]]`, facultatifs, avec l'accord du site |
| 0.16.0 | 17 | `logo`, facultatif |
| 0.15.0 | 17 | `roles` et `silent` dans `[discord]`, éteints par défaut |
| 0.14.0 | 17 | Rien |
| 0.13.0 | 17 | Rien |
| 0.12.0 | 17 | Rien |
| 0.11.0 | 17 | `join_message`, pour un message aux joueurs qui arrivent |
| 0.10.0 | 17 | Rien d'obligatoire. `time_limit`, `extension`, `old_key` et `discord_name` sont disponibles |
| 0.9.0 | 17 | `settings_from`, si des serveurs partagent leurs réglages |
| 0.8.0 | 17 | `fill_ranks`, pour lire les rangs à l'avance |
| 0.7.0 | 17 | Rien |
| 0.6.0 | 17 | `[discord]`, pour le bot |
| 0.5.0 | 17 | `donations`, pour accepter les dons |
| 0.4.0 | 16 | `theme_pictures` et `chat_prefix`, facultatifs |
| 0.3.0 | 16 | `weekly_track = false`, pour ne pas avoir de circuit de la semaine |
| 0.2.0 | 14 | Rien |
| 0.1.0 | 14 | |

## 0.57.0

- `/weekprizes` : d'autres prix pour une seule semaine, celle en cours ou la prochaine, après confirmation. Les prix habituels reviennent ensuite. Voir [Changer les prix d'une seule semaine](semaine.md#changer-les-prix-dune-seule-semaine).
- La base ne change pas.
- `/best-cps` montre aussi les temps du record choisi dans `/c`, et l'écart avec lui. Voir [Meilleur passage](records.md#meilleur-passage-à-chaque-checkpoint-045).

## 0.56.0

- La base ne change pas.
- Discord : l'annonce du circuit de la semaine invite à envoyer ses idées de circuits au propriétaire, à la place de la ligne sur le rôle à prendre.

## 0.55.0

- Quand le serveur de jeu donne un replay sans les temps des checkpoints, Warden le redemande une fois avant de l'envoyer à tmrpg.com. Le journal dit si le second les a.
- Un record n'est plus perdu pour tmrpg.com quand le serveur de jeu refuse d'abord le replay : Warden le redemande deux fois, et n'envoie que celui de la même course.
- Le replay qui part pour tmrpg.com sert aussi à lire le parcours de la course, au lieu de deux demandes au même moment.
- La base ne change pas.

## 0.54.0

- Discord : avec `track_of_the_week`, Warden annonce chaque lundi le nouveau circuit de la semaine et les deux premiers de la précédente, et mentionne le rôle. Voir [Discord](discord.md#être-mentionné-pour-le-circuit-de-la-semaine).
- La base ne change pas.

## 0.53.0

- Le nombre de circuits validés est entre crochets et en blanc devant le pseudo, dans le chat et dans `/players`. Voir [Messages](joueurs.md#messages).
- Sur un serveur sans `ranking`, ce nombre additionne RPG et Mini RPG. Il ne change plus avec le circuit en cours.
- `/cleared` est plus court : le nombre du joueur, la règle, et à quoi elle sert.
- `top_pages` lit peu à peu les pages des premiers de chaque classement de tmrpg.com, pour l'onglet « Cleared » de `/leaderboard`. Voir [Circuits](circuits.md#circuits-validés-051).
- Un clic sur son propre record compare avec celui-là. Avant, un autre de ses temps pouvait le remplacer, par exemple un record local moins bon que le record RPG cliqué. Voir [Records](records.md#comparer-sa-course).
- La base ne change pas.

## 0.52.0

- `/cleared` ne s'ouvre plus toute seule. La fenêtre de bienvenue garde sa ligne, qui y mène.
- Le nombre de circuits validés était trop bas, car la plupart des temps du site n'étaient pas encore lus. Avec `player_pages = true`, Warden lit la page d'un joueur sur tmrpg.com quand il est là : tous ses temps y sont. Les temps faits sur les serveurs comptent aussi, tout de suite. Voir [Circuits](circuits.md#circuits-validés-051).
- `warden numbers FICHIER` donne leur numéro TMX aux circuits qui n'en ont pas, pour les reconnaître sur ces pages. Voir [Installation](installation.md#commandes-du-programme).
- D'ici à ce que tous les temps soient lus, l'onglet « Cleared » de `/leaderboard` montre les joueurs dont la page est lue, et son titre le dit.
- La base passe au numéro 33, pour garder les records du monde de ces pages et leur date de lecture. `src/store/back-33.sql` la ramène au 32 : seuls eux sont perdus.

## 0.51.0

- Circuits validés : ceux dont le record du monde fait au moins 90 % du temps du joueur sur Warden RPG, 97 % sur Mini RPG, d'après tmrpg.com. Le temps à battre est sous Best times, le nombre de circuits validés dans l'onglet « Cleared » de `/leaderboard`, et ceux qui restent dans `/list notcleared`. Quand le record tombe, le circuit peut être à valider de nouveau. Voir [Circuits](circuits.md#circuits-validés-051).
- `/cleared` explique ce qu'est un circuit validé, avec le nombre du joueur. On y va depuis la fenêtre de bienvenue, la ligne « Clear », l'onglet « Cleared » et la liste « Not cleared ». La page s'ouvre seule une fois pour ceux qui connaissent déjà Warden.
- Le nombre de circuits validés est devant chaque pseudo dans `/players`, sur la fiche d'un joueur, et dans le chat avec `chat_prefix = true`. Les signes du rang et du gagnant de la semaine n'existent plus dans le chat. Voir [Messages](joueurs.md#messages).
- `/accounts check` montre les comptes qui sont peut-être au même joueur, car ils ont le même temps côte à côte sur plusieurs circuits de tmrpg.com, avec un bouton pour les relier. Voir [Administration](administration.md#comptes-dun-même-joueur-050).
- Le journal détaillé dit ce que contiennent les replays envoyés à tmrpg.com : certains partent sans les temps des checkpoints.
- La base passe au numéro 32, pour garder les temps de tmrpg.com et plus seulement les rangs. Ils arrivent peu à peu, sans demande de plus au site : le décompte est complet après environ trois semaines. `src/store/back-32.sql` la ramène au 31 : seuls ces temps sont perdus.

## 0.50.0

- `warden visits` reprend le nombre de visites de chacun sur un serveur avant Warden, depuis une sauvegarde de XAseco. `/stats`, `/active` et Server > Totals les comptent. Voir [Installation](installation.md#commandes-du-programme).
- Discord : avec `track_of_the_week = true`, un salon pour le circuit de la semaine, et un rôle que chacun prend ou non pour y être mentionné. Voir [Discord](discord.md#être-mentionné-pour-le-circuit-de-la-semaine).
- `/link <login> <login principal>` relie un autre compte à celui du même joueur, qui retrouve partout ses temps, ses points et ses statistiques. Rangs et interdictions ne passent pas d'un compte à l'autre, et rien n'est envoyé sous un autre login. Aussi `/unlink` et `/accounts`. Voir [Administration](administration.md#comptes-dun-même-joueur-050).
- Réparé : sur un long circuit à plusieurs, la course d'un joueur qui bat son meilleur temps était refusée, donc sa route et ses derniers secrecs attendaient encore la fin du circuit *(depuis la 0.48)*.
- La base passe au numéro 31. `src/store/back-31.sql` la ramène au 30 : seuls les liens entre comptes sont perdus. `src/store/back-30.sql` la ramène ensuite au 29 : seules les visites reprises sont perdues, et `warden visits` les reprend de nouveau.

## 0.49.0

- `/leaderboard` : l'attente des podiums de tmrpg.com est dite plus simplement, « Top 3 available in 1h 31min. »
- Le nombre de visites de chacun : sur la fiche d'un joueur (`/stats`), dans `/active`, et le total dans Server > Totals. Voir [Statistiques](statistiques.md).
- Textes anglais relus dans le jeu, sur Discord et sur le tableau de bord. Seuls changent ceux qui étaient faux ou peu naturels. Dans `/stats`, « PBs beaten » remplace « Own bests beaten », et dans `/list`, l'ordre « Longest unplayed first » remplace « Not played for long ».
- La base ne change pas.

## 0.48.0

- `/shuffle` mélange l'ordre des circuits du serveur, une fois, après confirmation. Aussi depuis le tableau de bord. Voir [Mélanger les circuits](circuits.md#mélanger-les-circuits-048).
- Quand un circuit dure longtemps à plusieurs, Warden lit seul le parcours d'un joueur qui bat son meilleur temps depuis le début du circuit. Sa route et ses derniers secrecs n'attendent plus la fin du circuit. Voir [Records](records.md).
- Réparé : sur un circuit qui contient des fantômes sans joueur, aucun parcours n'était lu, donc ni route ni secrec vérifié.
- `/leaderboard` : l'onglet Top 3 est toujours là pour tmrpg.com. Tant que ses podiums n'ont pas été lus, il dit quand ils arrivent. Voir [Classement des joueurs](statistiques.md#classement-des-joueurs-047).
- La base ne change pas.

## 0.47.0

- `/leaderboard` ou `/lb` : le classement des joueurs sur une seule page, avec le choix entre tmrpg.com et les records du serveur, et l'ordre : points, rang moyen, podiums ou circuits finis. `/top100`, `/topsums` et `/toprecs` ouvrent cette page, et montrent d'abord tmrpg.com. Voir [Classement des joueurs](statistiques.md#classement-des-joueurs-047).
- Un serveur sans `ranking` y montre les classements des autres serveurs ouverts.
- Le message qui prévient que le chat se cachera en roulant est plus court.
- Discord : avec `members_write = true`, tous ceux qui voient le chat d'un serveur y écrivent aux joueurs. Voir [Écrire dans le jeu](discord.md#écrire-dans-le-jeu).
- Discord : `/next`, `/restart`, `/kick` et `/relaunch`, pour le propriétaire du bot seul. Voir [Commandes](discord.md#commandes).
- Le bouton « Play it » de `/week` s'appelle « Juke », comme la commande. Sur le tableau de bord aussi, à la place de « Queue ».
- La base passe en version 29, pour les podiums de tmrpg.com. Ils arrivent avec la lecture suivante du classement.

## 0.46.0

- Un panneau « Track of the Week », sous Server switch : le circuit de la semaine, le temps qui reste et le prix du premier. Un clic ouvre `/week`. Sa croix le ferme, `/w week` le remet. Voir [À l'écran](semaine.md#à-lécran).
- La fenêtre de bienvenue commence par le circuit de la semaine.
- `/week` montre les prix même quand personne n'a encore de temps.
- La croix du chat passe par trois états : affiché, caché en roulant, désactivé. Elle reste à l'écran en roulant, et « Show chat » prend sa place quand le chat est désactivé. C'est le même réglage que dans Edit HUD et `/w`, et « Reset all » le remet à « affiché ». Voir [Cacher le chat](ecran.md#cacher-le-chat-041).
- Le journal dit combien de temps le serveur de jeu met à donner le replay d'une course (« the replay of a run »).
- Discord : `:nom:` dans un pseudo ou le chat du jeu montre l'emoji de ce nom ajouté au serveur Discord. Voir [Emojis](discord.md#emojis-046).
- La base ne change pas.

## 0.45.0

- `/pay` ne dit plus les frais tout de suite, car le jeu les prend quelques minutes après. Warden relit le solde et les dit une fois qu'il les a vus. Le deuxième prix de la semaine compte les frais du premier.
- `/map` : la date de sortie du circuit, celle de son premier envoi sur TMX. Voir [La fiche du circuit](circuits.md#la-fiche-du-circuit).
- `/best-cps` ou `/bcp` : le meilleur temps auquel chaque joueur est arrivé à chaque checkpoint, courses non finies comprises, pour chaque route. Les courses déjà faites y sont. Rien dans le chat. Voir [Meilleur passage](records.md#meilleur-passage-à-chaque-checkpoint-045).
- Un bouton « Best CPs » au-dessus de « Secrecs ». Il se déplace, s'agrandit et se cache seul dans Edit HUD. Des listes de records agrandies qui descendraient sous lui passent dans une colonne à côté.
- Discord : un emoji écrit `:red_car:` dans un pseudo ou le chat s'affiche, même quand son nom contient un `_`.
- Dedimania reçoit aussi les temps quand le circuit recommence, par `/restart` ou `/replay`. Avant, ils attendaient qu'un autre circuit commence.
- Un nouveau premier de Dedimania est envoyé dès qu'il est roulé, sans attendre la fin du circuit. Voir [Dedimania](services.md#dedimania).
- Dedimania sait qui joue sur un serveur ouvert, pour montrer le dernier serveur de chaque joueur. Un serveur de membres n'annonce personne, sauf avec `tell_players`.
- Warden est un logiciel libre, sous licence GPL-3 ou plus récente.
- Base 28 : la date de sortie des circuits. Elle arrive avec la prochaine lecture de TMX, quand le circuit est joué, sans demande de plus.

## 0.44.0

- Ce qui se cache en roulant ne part plus qu'au premier checkpoint, jamais au départ. La liste des temps du jeu à chaque checkpoint, en bas à droite, part aussi avec « All panels ». Voir [Écran et thèmes](ecran.md#cacher-en-roulant-041).
- Edit HUD : dans la liste, un clic sur un panneau ou sur le chat passe par affiché, caché en roulant, puis désactivé.
- La croix qui cache le chat, au-dessus du « + » du jeu, est là tout le temps et plus seulement dans `/w edit`. « Show chat », au même endroit, le remet.
- Après une relance, ou au retour sur un circuit, RPG Records et Dedimania gardent les temps faits ici que le site ne montre pas encore. L'ancien classement ne revient plus, et un temps moins bon n'est plus annoncé comme un record.
- Dedimania reçoit toujours le meilleur temps de la partie : après une relance, un temps moins bon pouvait prendre sa place.
- `/pay` montre les frais comme un maximum. Les frais lus juste après un prix de la semaine sont notés dans le journal de Warden. Le jeu en prend sans doute plus tard, voir [Payer un joueur](semaine.md#payer-un-joueur).
- `/ignore` n'existe plus. Sans `chat_prefix`, le chat ne passe plus jamais par Warden.
- La base ne change pas.

## 0.43.0

- `/pay <login> <coppers>` : un MasterAdmin envoie des coppers du compte du serveur, dans le jeu seulement. Une fenêtre montre d'abord les frais et le solde, et prévient s'il ne reste plus assez pour les prix de la semaine. Un paiement ne part qu'une fois, et ses frais réels sont dits à la fin. Voir [Payer un joueur](semaine.md#payer-un-joueur).
- `/prizes` : un bouton « Pay » paie un prix de la même façon.
- La base ne change pas.

## 0.42.0

- [Circuit de la semaine](semaine.md) : le gagnant garde le titre « Weekly Winner » jusqu'à ce qu'un autre gagne. À temps égal, le premier qui l'a fait est devant.
- Prix de la semaine : un prix que le serveur ne peut pas payer, que le jeu refuse ou dont la réponse se perd n'est plus jamais réessayé. Une alerte dit au propriétaire qui payer, combien et ce qui manque : dans le salon `logs` de Discord, en haut du tableau de bord, dans le jeu et dans le journal. `/prizes` en donne la liste. Toujours éteint sans `weekly_prizes`.
- `comment` : la description du serveur dans la liste du jeu. Elle peut citer le nom d'un autre serveur, avec ses couleurs, et change en même temps que lui.
- La base ne change pas.

## 0.41.0

- Les panneaux peuvent se cacher pendant la course et revenir à l'arrêt : tous d'un coup dans `/w` ou `/w edit`, et un par un dans `/w edit`, où le choix d'un panneau gagne sur celui de tous. Le chat a son réglage à part, et une croix dans `/w edit` pour le cacher pour de bon. Rien ne change sans le demander. Voir [Écran et thèmes](ecran.md).
- Quand Warden laisse tmrpg.com tranquille pendant un jour après cinq replays absents, se comparer à un record sans replay ne prolonge plus ce jour. Un refus du site, si.
- Après une relance au milieu d'un circuit, la première lecture des parcours est comptée une demi-fois plus longue : Warden dépassait parfois l'arrêt permis du jeu.
- La base ne change pas.

## 0.40.0

- Warden ne demande plus à tmrpg.com le replay d'un record qui vient de Dedimania : le site ne l'a jamais. Il en trouve donc plus parmi les 30 qu'il lit par jour, et ne s'arrête plus un jour entier pour cinq absents de suite aussi souvent.
- Une réponse de tmrpg.com qui refuse un replay n'est plus prise pour un replay absent : les lectures en arrière-plan s'arrêtent aussitôt.
- `/nextmap` : le circuit qui vient ensuite, le premier de la file ou le suivant de la liste du serveur.
- Tableau de bord : le nom du circuit en cours de chaque serveur ouvre sa page sur tmrpg.com, dans un nouvel onglet. Sans lien quand le circuit n'y est pas.
- La base ne change pas.

## 0.39.0

- Se comparer à un record d'une autre route montre l'écart à chaque checkpoint, comme pour tout autre record. Le « ? » venu en 0.37 n'est plus là, dans `/c`, à côté du temps, dans Gap History ni dans `/cptms rpg 3`.
- Un joueur qui n'a jamais fini le circuit et n'a aucun temps connu est mieux aidé : Warden lit son parcours régulièrement, et lui dit quand il a peut-être raté un checkpoint. Rien s'il suit une route que quelqu'un a déjà finie, sur le serveur ou dans un replay que Warden a lu. Les autres joueurs gardent « You left the route of the world record. »
- Les « ? » de `/cptms` disparaissent peu à peu : tant que quelqu'un joue un circuit, Warden y lit un replay de TMX toutes les cinq minutes, au plus 100 par jour, pour connaître la route de chaque record, d'abord ceux des joueurs présents. Ceux lus avant la 0.37 sont relus une fois.
- Avec le nouveau réglage `fill_replays`, éteint au départ, il lit de même les replays de tmrpg.com que TMX n'a pas, au plus 30 par jour. Leurs temps intermédiaires viennent avec.
- Un replay n'est jamais demandé deux fois, même s'il n'existe pas.
- Sur un circuit qui a plusieurs routes, se comparer à un record RPG lit aussi la sienne.
- Les records de TMX n'affichent plus les temps faits avant la dernière mise à jour du circuit sur TMX, sauf si le même temps est connu sur ce circuit par tmrpg.com, Dedimania ou le serveur.
- Warden ne lit plus ces replays, ni ceux d'une course dont il connaît déjà la route et les temps intermédiaires grâce à l'autre site ou au serveur.
- Quand TMX refuse une demande, Warden ne lui demande plus que ce qu'un joueur attend, pendant un jour au moins.
- Une relance de Warden au milieu d'un circuit n'oublie plus les courses finies dont il doit encore lire le parcours : leur route s'affiche ensuite dans `/secrecs` et `/cptms`.
- Warden retient d'un circuit à l'autre, et quand il est relancé, combien de temps une lecture arrête le jeu. Il ne fait plus de longue pause pendant une course juste après une relance.
- Warden lit les parcours dès qu'un checkpoint peut lui apprendre quelque chose, avec 5 secondes au moins entre deux lectures au lieu de 30. Avant, « New secrec » et « You left the route » pouvaient venir bien après.
- Plus une lecture arrête le jeu, plus la suivante attend : 17 secondes après un arrêt de 0,1 seconde, une minute après 0,3 seconde, deux minutes après 0,5 seconde.
- Pendant un circuit, une lecture peut arrêter le jeu 0,5 seconde quand quelqu'un vient de finir (nouveau réglage `pause_at_finish`), et 0,3 seconde sinon (`pause`, 150 au départ avant).
- À la fin du circuit, Warden lit toujours les parcours qui lui manquent, même si cela prend quelques secondes. `pause_at_end` vaut 10000 au départ au lieu de 1000. Une valeur déjà écrite dans le fichier de réglages reste comme elle est.
- Un joueur resté plus de 36 minutes sur un circuit y garde ses routes et ses messages de secteurs : Warden croyait que le jeu ne notait plus son parcours. Ce n'est vrai que sur un serveur où `VehicleNetQuality` est à 1.
- Gap History a une ligne de moins au départ, neuf au lieu de dix, et s'arrête juste au-dessus de la ligne où l'on écrit dans le chat. Ceux qui l'ont réglé dans `/w edit` gardent leur place et leur nombre de lignes.
- Le bouton « Edit », en haut à gauche, s'appelle « Edit HUD », pour qu'on voie que l'écran se règle. Il ouvre toujours `/w edit`.
- « You left the route of the world record. » ne revient plus à chaque course : chacun ne le lit qu'une fois par circuit, même après un `/restart` ou une relance de Warden.
- Chacun peut couper pour soi les messages de secteurs, « New secrec » et « You left the route » : bouton « Sector messages » dans `/secrecs`, ou `/s messages off`. Le choix est gardé, et vaut sur tous les serveurs.
- Une nouvelle commande du programme, `warden routes`, retrouve la route des courses finies dans un replay sauvegardé à la main, quand Warden n'a pas pu les lire pendant le jeu.
- Base en version 27. Pour revenir à la 0.38, remettre la sauvegarde faite avant l'installation, ou `DROP TABLE replays_asked`, `DROP TABLE tmx_rest`, puis `PRAGMA user_version = 26`.

## 0.38.0

- L'écart du dernier secteur, à côté de l'écart total en course, est éteint pour tout le monde. Un bouton « Sector gap » dans `/c` l'allume, ou `/c sector on`. Il est alors là dès le premier checkpoint. Le choix est gardé, et vaut sur tous les serveurs.
- Le bouton « Secrecs » reprend la taille d'écriture de Best times, comme avant la 0.37. Les places et les tailles choisies dans `/w edit` ne changent pas.
- Un circuit retiré ne revient plus dans la liste de Warden jusqu'à la relance, et aucun autre n'y manque : la liste est lue une fois le retrait fini, et relue si elle change pendant la lecture.
- En passant d'un serveur à un autre, plus aucun panneau de l'ancien ne reste figé à l'écran, comme le temps restant sur un serveur sans limite de temps.
- Dans `/secrecs`, chaque route a ses propres meilleurs temps. Un même passage n'est plus partagé entre deux routes, sauf au début, tant qu'elles sont pareilles. Les temps déjà faits retournent chacun dans leur route.
- « New secrec » ne nomme plus la route : c'est toujours celle où roule le joueur.
- Un temps dont Warden ne connaît pas la route n'est plus montré là où il pourrait venir de plusieurs routes. Il n'est pas effacé.
- Les routes 2, 3… gardent leur numéro, même si l'une devient plus rapide que l'autre. Un « Reset » ne les oublie plus, et ne les fait plus annoncer de nouveau.
- « You probably missed a checkpoint » et « is unusually fast » ne viennent plus quand la route du record du monde est connue. « You left the route of the world record. » suffit.
- « New secrec » n'oublie plus un temps que Warden avait d'abord trouvé trop rapide, et garde l'ordre des secteurs après cet avertissement.
- Avec `warn = 0`, Warden lit quand même la route du record : la route 1 de `/secrecs` est la bonne.
- La statistique « Sector records » compte les secteurs de toutes les routes.
- Base en version 26. Pour revenir à la 0.37, remettre la sauvegarde faite avant l'installation, ou `ALTER TABLE routes DROP COLUMN number`, puis `PRAGMA user_version = 25`.

## 0.37.0

- `/cptms` ne compare plus que des records de la même route. Quand un circuit a plusieurs routes connues, une colonne « Route » donne le numéro de `/secrecs`, ou « ? » quand la route n'est pas connue. Un écart se calcule avec le premier de la même route, et une course marquée « ? » n'en a pas. Avec une seule route, rien ne change.
- Dans `/cptms`, un bouton par route utilisée, à droite des autres, avec « All Routes » choisi au départ. `/cptms route 2` ouvre directement une route.
- Les boutons Dedi et TMX de `/cptms` ne sont plus là quand la liste de tmrpg.com est lue, car elle reprend leurs courses. `/dedicptms` et `/cptms tmx` ouvrent toujours leurs classements.
- En course, l'écart du dernier secteur est en petit à côté de l'écart total : `+2.79 (+0.48)`.
- « Sectors Live » devient « Gap History », seulement pour qui regarde un joueur : à chaque checkpoint, le temps, l'écart total et celui du secteur. Le temps du secteur n'y est plus. `/w gaps` le montre ou le cache, et `/w mysectors` n'existe plus.
- La fenêtre de `/c` montre la dernière course, terminée ou non, jusqu'au premier checkpoint de la suivante. Elle n'a plus la colonne des temps du record. Ses choix sont Next, PB, RPG 1 ou Dedi 1, et Off ; « Others » ouvre les listes de `/cptms`.
- Avec `/c` aussi, l'écart entre deux courses sur des routes différentes est « ? ».
- « New secrec » ne se trompe presque plus sur une route que personne ne connaît, surtout après un « Reset ». Quand la course ne ressemble plus à celle du record du monde, le message attend que Warden ait lu où le joueur est passé. Le jeu ne s'arrête pas plus souvent pour cela.
- Dans `/w edit`, « Secrecs » et « Best times » sont deux panneaux : chacun se déplace, s'agrandit et se cache seul. Ceux qui les avaient déplacés ou cachés les retrouvent pareils.
- Les Server tiles sont sous Server switch, au lieu d'être cachées par lui. Elles remontent sous les boutons quand il n'est pas là, et le suivent quand il est déplacé.
- Dans `/w edit`, des panneaux se lient : ceux du dessous remontent quand celui du dessus est plus court ou disparaît, comme le faisaient les listes de records. Un clic sur « Attach here », sous un autre panneau, lie celui qui est choisi. Déplacer le premier déplace tout le groupe, déplacer un autre l'en sort. Les places déjà choisies ne changent pas.
- Déplacer « Checkpoint » dans `/w edit` ne déplace plus « Compared time » à la visite suivante.
- « Add to favourites » n'est plus dans `/welcome` ni `/w` : ce lien faisait quitter le serveur. Le menu Échap du jeu ajoute le serveur aux favoris sans cela. `favourite_link` n'a plus d'effet et peut être retiré.
- Le guide TMNF du tableau de bord commence par un nouveau chapitre : comment créer un serveur, du compte à la mise en ligne, avec ou sans contrôleur.
- Base en version 25. Pour revenir à la 0.36, remettre la sauvegarde faite avant l'installation, ou `ALTER TABLE replay_times DROP COLUMN gates`, puis `PRAGMA user_version = 24`.

## 0.36.0

- Nouveau panneau « Server switch », sous les boutons : les autres serveurs publics, avec leur nom aux couleurs du moment et leur nombre de joueurs. Un clic y emmène, après une question si une course est en cours. La croix le ferme, `/w switch` le remet.
- La croix de Checkpoints Live le cache complètement, comme dans `/w edit`, au lieu de laisser un petit bouton. Warden le dit dans le chat : « Checkpoints Live is off: /w live. » `/cplive` le remet aussi. Pour ceux qui l'avaient déjà réduit, il est caché.
- `/karma details` et le panneau ManiaKarma montrent à tous les joueurs qui a voté quoi, comme avant. Quand ManiaKarma compte plus de votes que la liste, elle donne le total : « 41 votes on all servers ». Un joueur dont Warden ne connaît pas le pseudo s'appelle « Unknown player », sans son login.
- Le thème Parchment est proposé à tous les joueurs dans `/w theme`, plus seulement au MasterAdmin. Le thème de départ reste Classic.
- `/gap` et les aspects Line, Ribbon, Edge, Table et Flash n'existent plus. L'écart s'affiche toujours au-dessus du temps, comme dans XAseco. Ceux qui avaient un autre aspect retrouvent celui-ci, à sa place habituelle. « Compared time » se cache, se déplace et s'agrandit toujours dans `/w edit`.
- `/donate` compte un don même si le joueur accepte pendant une relance de Warden, et une seule fois. Une question sans réponse n'empêche plus d'en poser une autre après cinq minutes.
- `/donate` répond à un compte Nations : « This requires a TM United Forever account! » Quand le joueur refuse dans le jeu, il lit « Transaction refused! »
- `/help` ne montre `/donate` et `/topdons` que sur un serveur qui accepte les dons.
- Warden ne se trompe plus sur le parcours d'un joueur resté longtemps sur un circuit : le serveur de jeu n'en garde que les 36 premières minutes environ. Au-delà, il ne devine plus sa route, au lieu de la confondre avec celle d'une course plus ancienne. « You left the route of the world record. » ne lui vient donc plus.
- « New secrec » donne le numéro du checkpoint que le joueur vient de passer. Il ne nomme une route que si la section a un autre numéro dans `/secrecs`, sur une route qui n'y est pas encore.
- Les « New secrec » d'une course viennent dans l'ordre des sections. Après un « Reset », ils arrivent aussi plus vite : un temps proche de celui du record du monde n'attend plus la lecture du parcours.
- Base en version 24. Pour revenir à la 0.35, remettre la sauvegarde faite avant l'installation, ou `DROP TABLE bills`, puis `PRAGMA user_version = 23`.

## 0.35.0

- Un joueur qui prend une autre route que le record du monde le lit dans le chat, lui seul, une fois par course : « You left the route of the world record. »
- Un joueur qui finit sur une nouvelle route le lit dans le chat : « New route found: Route 2 in /secrecs. »
- « New secrec » ne se trompe plus de section là où deux routes connues se séparent, même après un « Reset ». Warden regarde d'abord où le joueur est passé : le message peut arriver jusqu'à 30 secondes plus tard à cet endroit.
- Quand un circuit a plusieurs routes, « New secrec » nomme la route : « New secrec in sector 7 of route 1: 3.81 (-0.33) ».
- Dans `/secrecs`, la route 1 est toujours celle du record du monde, quand Warden la connaît.
- Sur le tableau de bord, « Guide » ouvre le guide TMNF, à côté de la documentation.
- Base en version 23. Pour revenir à la 0.34, remettre la sauvegarde faite avant l'installation, ou `DROP TABLE record_routes`, puis `PRAGMA user_version = 22`.

## 0.34.0

- Le message « New secrec » va aussi aux spectateurs qui regardent le joueur à cet instant.
- « New secrec » ne compare plus deux sections différentes quand le joueur prend les checkpoints dans un autre ordre. Une exception : la première section où il quitte une route connue, quand son temps est proche du meilleur.
- Après une relance au milieu d'un circuit, Warden compte aussi ce qui a été roulé avant. Il ne demande donc plus au serveur de jeu, pour `/secrecs`, une lecture qui arrêterait le jeu plus longtemps que `pause`.
- La base ne change pas.

## 0.33.0

- Dans `/secrecs`, un bouton « Reset » pour le MasterAdmin : seules les courses commencées ensuite comptent sur ce circuit. Rien n'est effacé, et « Undo reset » remet tout.
- Un joueur qui bat le meilleur temps d'une section le lit dans le chat, lui seul, avec l'écart : « New secrec in sector 5: 3.20 (-0.12) ».
- Les textes du jeu disent « sector » au lieu de « section », comme Sectors Live.
- Quand tmrpg.com refuse une demande (403 ou 429), Warden ne lit plus rien du site en arrière-plan pendant un jour, ou plus longtemps si le site le demande. Une relance n'y change rien. Seul le circuit joué est encore demandé, et les replays à envoyer attendent aussi ce délai.
- Personne ne peut cacher le temps de section d'un autre joueur, sauf un modérateur.
- `/help` dit que `/secrecs` accepte aussi `ideal` et `hidden`, et que `/delsec` cache un temps.
- Base en version 22. Pour revenir à la 0.32, remettre la sauvegarde faite avant l'installation, ou `ALTER TABLE maps DROP COLUMN sections_since`, `ALTER TABLE routes DROP COLUMN time_since`, `DROP TABLE site_rest`, puis `PRAGMA user_version = 21`.

## 0.32.0

- Un message privé prévient le joueur dont le temps dans une section est étonnamment rapide : il a peut-être raté un checkpoint. La comparaison se fait avec les courses du serveur et les records du monde.
- Dans `/secrecs 5`, chacun peut cacher ses propres temps avec « Hide », et les rendre.
- Sectors Live a le même fond que les listes de records.
- L'image du réglage `logo` est aussi en haut de `/w` et `/welcome`.
- Avec `refresh_ranks`, les rangs de tmrpg.com sont relus sur les circuits où un record récent est tombé, et sur quelques autres chaque jour.
- Le numéro TMX d'un circuit est lu dans le nom de son fichier quand il y est.
- Base en version 21. Pour revenir à la 0.31, remettre la sauvegarde faite avant l'installation, ou `ALTER TABLE maps DROP COLUMN ranks_at`, `DROP TABLE site_activity_asked`, puis `PRAGMA user_version = 20`.
- Tableau de bord : le logo de Warden dans l'onglet, l'en-tête, la page de connexion, la documentation et l'icône sur l'écran d'accueil d'un téléphone.

## 0.31.0

- `/topsums rpg` et `/toprecs rpg` comptent tous les joueurs de tmrpg.com, même ceux qui ne sont jamais venus. Sur un serveur sans `ranking`, `/top100` et `/avg` aussi.
- `/toprecs rpg` reprend les nombres du classement du site. Les autres sont comptés sur les circuits dont le classement a été lu : le titre dit combien.
- Pour `/secrecs`, Warden laisse au moins 30 secondes entre deux demandes au serveur de jeu. `pause` vaut 150 au départ, et `pause_at_end` limite la demande de fin de circuit.

## 0.30.0

- Dans les listes Local, Dedimania et RPG de l'écran, un point vert signale les joueurs connectés, et leurs temps passent avant ceux des absents. Les trois premiers, sa ligne et ses deux voisines, et la dernière place restent toujours.

## 0.29.0

- `/secrecs` reconnaît les routes. Chaque ordre des checkpoints qui mène à l'arrivée a son bouton, le plus rapide d'abord. Warden demande pour cela au serveur de jeu où étaient les voitures.
- Les courses en cours comptent aussi dans `/secrecs`.
- Un bouton Discord à côté de Warden, Help et Edit, quand `invite` est mis.
- Un lien « Add to favourites » dans `/welcome` et `/w`, pour le MasterAdmin seul tant que `favourite_link` n'est pas mis.
- Base en version 20. Pour revenir à la 0.28, remettre la sauvegarde faite avant l'installation, ou retirer les deux tables `section_places` et `routes` puis écrire `PRAGMA user_version = 19`.

## 0.28.0

- Dans les fenêtres Local, Dedimania et RPG, un point vert devant le nom signale les joueurs connectés au serveur.
- `/chars` sur le tableau de bord classe mieux les derniers caractères ajoutés.

## 0.27.0

- Nouveau panneau « Sectors Live » : les dix derniers secteurs, avec l'écart sur chacun et l'écart total. Montré en spectateur, caché en jouant, et réglable séparément pour les deux.
- La fiche d'un joueur, avec `/stats`, montre ses points sur tmrpg.com, avec son rang, en bas de la colonne de chaque serveur. Le tableau de bord aussi.
- Dans `/c`, « Next » en spectateur donne le record suivant du joueur regardé, ou le dernier s'il n'en a pas, même quand ce joueur se compare à un autre record.
- `/playtime` : depuis combien de temps le circuit en cours est joué. Cette durée, montrée aussi sur le tableau de bord, survit à `/w relaunch`.
- Plus de message aux MasterAdmin quand le nom du serveur change : `tell_names` n'a plus d'effet et peut être retiré, `/names tell` et `/names quiet` n'existent plus.
- Le lien Discord de `/w` et `/welcome` est en http, le seul que le jeu ouvre depuis une fenêtre.

## 0.26.0

- Les liens vers la page d'un circuit sur tmrpg.com s'ouvrent de nouveau, dans la partie RPG ou Mini RPG du site.
- `/discord` donne le lien du Discord. Il est aussi dans `/w` et `/welcome`.
- `/chars` : le film attend un clic sur « Start ». Avant, il cachait le chat même quand rien ne s'affichait.
- Un message avec un emoji, écrit depuis Discord ou le tableau de bord, part sans lui. Le jeu refusait le message entier.
- `/compare` : la colonne du record s'appelle « Record », et celle du joueur regardé « Current », dès le départ. « My best » devient « PB ». Les deux moitiés sont plus écartées, et « Look » est à droite.
- `/names` : durée de chaque nom du serveur, réglable en jeu ou depuis le tableau de bord pour tous les serveurs à la fois.
- `tell_names` : les MasterAdmin présents sont prévenus de chaque nouveau nom du serveur.
- `names` : changer de nom ne s'écrit plus dans le journal ordinaire.
- `/chars` : plus de page « Emoji », le jeu refuse ces codes.
- Tableau de bord : une ligne de commande pour chaque serveur, et des boutons pour prolonger, changer le temps qui reste et recommencer le circuit. Le temps qui reste s'affiche aussi.
- `/pass` pendant un vote pour prolonger prolonge le circuit. Il le passait.

## 0.25.0

- `/ztrack` : la fenêtre ouverte se met à jour à chaque checkpoint, le sien ou celui du joueur regardé, et suit la page.
- `/chars` : ce que l'on déduit est déjà coché, en jaune. « Page OK » valide la page, « Everything OK » le reste du groupe. « Guesses » réunit tout ce qui reste à valider, en commençant par le moins sûr.
- `/chars` : « Film » ne montre plus que les caractères dont on ne sait rien, en moins d'une minute.
- `names` : le nom du serveur peut changer tout seul, toutes les 20 minutes. Éteint par défaut.
- `plain_name` : un nom simple et fixe partout hors du jeu.

## 0.24.0

- Le temps de jeu ne s'arrête que pour un joueur sûrement absent : aucun checkpoint dans sa course, et quinze minutes sans signe de vie.
- Un joueur inactif n'est plus envoyé parmi les spectateurs. `/afk` ne change pas.
- Quand il n'y a que des spectateurs, le circuit est relancé après 3 h 50, pour que le jeu n'en change pas tout seul.
- `/chars` : « Film » fait défiler tous les caractères, pour savoir par une vidéo lesquels le jeu dessine.

## 0.23.0

- Un joueur inactif, ou qui écrit `/afk`, passe bien spectateur. Warden le libérait une seconde après, parfois avant que le jeu l'ait déplacé : il restait en piste.

## 0.22.0

- `/chars` : « New » essaie 44 familles rares sur une seule page, et n'ouvre que celles que le jeu affiche. « Emoji » essaie les codes longs.
- Un thème ne change plus les couleurs choisies dans un pseudo, un nom de circuit ou de serveur, dans aucun panneau ni aucune fenêtre.
- Serveur de membres : un inconnu qui attend n'est plus jamais expulsé. S'il repasse joueur, il est remis en spectateur, à chaque fois. La fenêtre dit mieux qu'il faut un membre sur ce serveur, pas seulement en ligne.
- Tableau de bord : la page « Caractères spéciaux », dans « Docs », montre les caractères cochés dans `/chars`, par catégorie.
- Discord : le message du salon `roles` et la réponse au bouton préviennent que les salons d'un serveur sont très actifs, et disent comment les rendre muets.

## 0.21.0

- Serveur de membres : sans membre présent, un inconnu n'est plus expulsé. Il attend en spectateur, avec une fenêtre et un bouton pour rejoindre chaque serveur de `join_servers`. S'il repasse joueur malgré tout, il est remis en spectateur, puis expulsé à la troisième fois. Il peut jouer dès qu'un membre arrive.
- `/w` n'a plus d'onglets : une ligne « Theme » donne le thème actuel et ouvre la liste, comme `/w theme` et `/w style`.
- Un record présent à la fois sur TMX et parmi les replays envoyés garde les deux liens de lecture : pour l'un d'eux, la 0.20 ne donnait que le mauvais.

## 0.20.0

La 0.19 n'a jamais été installée : elle est comprise ici.

- `/w` a un bouton « Welcome message », qui ouvre `/welcome`.
- Thème Parchment : le bouton lecture est plus grand, et se voit aussi sur la ligne rouge du joueur.
- Le bouton lecture reste réservé aux replays sûrs : ceux de TMX et ceux envoyés par Warden. Pour ces derniers, le lien ne donne plus que le bon fichier.
- Se comparer à un record absent de TMX ne demande plus qu'un fichier à tmrpg.com, au lieu de deux.

## 0.18.0

- Dans « RPG Records », un petit bouton lecture sur les records dont le replay est connu : une pression ouvre le lecteur de tmrpg.com. Dans `/rpgrecs`, « Replay » n'est plus que sur ceux-là.
- Un replay est connu quand TMX a un replay du même temps, quand Warden l'a envoyé à tmrpg.com, ou quand il l'y a lu. Aucune requête de plus.
- La base passe en version 19 : un retour à la 0.17 demande la sauvegarde d'avant.

## 0.17.0

- `/avg`, `/top100` et l'arrivée d'un joueur montrent le classement de tmrpg.com, avec le score, avec `ranking`. Entre deux lectures, un nouveau record corrige le rang moyen et le nombre de circuits ; le score attend la lecture suivante.
- Se comparer à un record RPG lit ses checkpoints dans le replay de tmrpg.com, avec `replays = true`.
- La base passe en version 18 : un retour à la 0.16 demande la sauvegarde d'avant.
- Discord : avec `roles`, les salons des serveurs se cachent bien pour ceux qui n'ont pas choisi le serveur.

## 0.16.0

- En haut à gauche, trois boutons : Warden, Help (l'ancien Menu) et Edit. Le réglage `logo` met une image sur Warden.

## 0.15.0

- `/rpgrecs` : un bouton « Replay » sur chaque record ouvre la course sur tmviewer.achepta.com.
- Discord : un salon `roles` où chacun choisit les serveurs qu'il voit, avec `roles = true`. Avant de revenir à la 0.14, relancer avec `roles = false`.
- Discord : arrivées, records et chat sans notification, avec `silent = true`.

## 0.14.0

- L'horloge du temps restant avance à chaque seconde pile, quoi que fassent les joueurs.
- Dans une fenêtre étroite, les noms longs des listes de records se resserrent au lieu d'être coupés.
- `/thisweek on` et `/nextweek on` font comme `auto`.
- Statistiques et arrivées plus rapides.

## 0.13.0

- Le temps qui reste est affiché avec les secondes, sous ManiaKarma, comme sur les autres serveurs.
- `/timeleft` fixe le temps qui reste sur le circuit, pour les modérateurs et administrateurs.
- `/w edit` : bouton « Done » plus sobre.
- `/thisweek`, `/nextweek` et `/week` disent quand le serveur n'a pas de circuit de la semaine.

## 0.12.0

- La comparaison reste affichée au départ, avec le dernier écart de la course d'avant.
- Le temps qui reste sur le circuit est affiché à droite, dans un nouveau panneau « Time left ».
- `/w edit` : le bouton « Done » est mis en avant.
- Sur Discord et le tableau de bord, un pseudo avec des lettres hébraïques, arabes ou hindi s'affiche dans l'ordre du jeu.
- Le choix des caractères dans `/chars` n'est plus noté dans le journal d'activité.
- La fenêtre de bienvenue ne s'ouvre plus toute seule dès qu'une commande a été utilisée, et le dit.
- Plus de message ni d'action à l'approche des quatre heures tant que quelqu'un est sur le serveur.
- `/extend` peut ajouter plus que la durée réglée du circuit.

## 0.11.0

- Listes à l'écran : la dernière place reste visible, et un trait marque les places qui manquent.
- `/afk` : prévient qu'on s'absente et passe en spectateur.
- `/extend` à tout moment. Sans vote pour les amis, modérateurs et administrateurs, et possible en spectateur.
- `join_message` : un message dans le chat pour chaque joueur qui arrive.
- `/timelimit` : durée des circuits réglable en jeu.
- `/thisweek off` : plus de circuit de la semaine.
- `/s ideal` montre l'écart entre le record de chacun et son temps idéal.
- En spectateur, la comparaison du joueur suivi revient après une relance.
- smoke, veil et midnight : les mêmes boutons, avec une barre à gauche, et un trait sous les cases cliquables des listes.
- veil : plus de fond noir derrière Checkpoint et Best times.
- `/recs` et la fenêtre Local Records montrent tous les records du serveur.
- Tableau de bord : cette documentation, derrière le mot de passe.

## 0.10.0

- **Durée des circuits** : `time_limit`, rappels à dix minutes et à une minute, vote `/extend`.
- `/cplive` montre ou cache Checkpoints Live.
- `/s ideal` : classement des temps idéaux.
- Nouvelle fenêtre de bienvenue, et `/welcome` pour la rouvrir.
- En spectateur, `/c` suit son propre choix, gardé après une relance.
- `/w edit` : bouton « Done », confirmation de « Reset all », Checkpoint et Compared time séparés.
- `/gap` garde sa fenêtre ouverte.
- `/w shortcuts` ne montre que ce qu'on a le droit de faire. Une commande mal écrite reçoit une réponse.
- Fiche d'un joueur par serveur.
- Numéros des circuits par étoiles, de la plus haute à la plus basse. « By stars » compte aussi les circuits finis sur tmrpg.com.
- `/nextweek auto` et `/thisweek auto`.
- `/mode` : points de chaque manche au choix.
- `/chars` : toutes les familles de caractères.
- Une forme de boutons pour chaque thème sombre. Lignes sans fond dans parchment.
- Discord : bons noms de serveurs, et `discord_name`.
- `old_key` change le nom court d'un serveur sans rien perdre.

## 0.9.0

- `settings_from` : deux serveurs partagent boutons, modes et caractères.
- `/karma details` : qui a voté quoi. Un clic sur le panneau ouvre cette fenêtre.
- Discord : une catégorie par serveur.
- Couleur unie derrière les images d'un thème, le temps qu'elles arrivent.

## 0.8.0

- `fill_ranks` : les rangs RPG sont lus une seule fois pour tous les serveurs.
- Un serveur sans circuit de la semaine n'en montre plus aucune trace.
- Images des thèmes chargées à l'avance.
- Correction de l'import des temps de section.

## 0.7.0

- `/s`, nom court de `/secrecs`.
- Raccourcis plus clairs, et rappels que l'on coupe avec `/w reminders`.
- Les tableaux de temps s'ouvrent sur le classement qui a des temps.
- Statistiques pour ce serveur ou pour tous.

## 0.6.0

- Bot Discord : salons, écriture dans le jeu, `/thisweek` et `/nextweek`.
- Un serveur vide redémarre le circuit avant la limite de quatre heures.

## 0.5.0

- `/donate` et `/topdons`.
- Fenêtre de bienvenue.

## 0.4.0

- Thèmes smoke, veil, midnight, et parchment à l'essai.
- `/gap` : cinq nouvelles façons de montrer l'écart.
- `/list` : tri par son meilleur ou son plus mauvais rang.
- Signe du rang devant les noms du chat.

## 0.3.0

- Circuit de la semaine : `/week`, `/nextweek`, `/thisweek`, gagnant, classement, coppers facultatifs.
- Un panneau par classement de records, avec sa largeur et ses lignes.
- `/image`.
- Actions depuis le tableau de bord.

## 0.2.0

- `/w edit` : panneaux à déplacer, agrandir et cacher.
- `/mode` et `/endround` : Rounds et Cup.
- `/avg` et `/top100`.
- `/ignore`.
- `/chars`.
- Copie de la base vers un autre ordinateur.

## 0.1.0

Première version : records locaux, RPG, Dedimania et TMX, comparaison, temps intermédiaires et de section, liste, file et votes, karma, statistiques, rangs et modération, journal, boutons, import de XAseco, sauvegardes, données pour le tableau de bord.
