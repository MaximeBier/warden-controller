# Records et comparaison

## Quels records

Warden montre quatre classements pour chaque circuit.

| Classement | Contenu |
|---|---|
| Local | Les temps faits sur les serveurs de Warden. Tous sont gardés, les 100 premiers sont annoncés à tout le monde |
| RPG | Les records de tmrpg.com, avec les étoiles du circuit |
| Dedimania | Les 30 premiers de Dedimania |
| TMX | Les meilleurs replays publiés sur TMX, sans ceux d'avant la dernière mise à jour du circuit *(0.39)*. Un temps d'avant reste quand il est connu sur ce circuit par tmrpg.com, Dedimania ou le serveur. Les autres sont écartés, même quand la mise à jour n'a pas changé le circuit : TMX aussi les classe à part |

Chaque temps local est gardé avec tous ses temps intermédiaires. Un clic sur un record compare sa course avec lui. Un clic sur le titre d'un panneau ouvre le classement complet. Pour les records locaux, la fenêtre les montre tous, et non plus les 100 premiers. *(0.11)*

Dans ces grandes fenêtres, un point vert devant le nom signale les joueurs connectés au serveur, sauf pour TMX, qui ne donne pas les logins. *(0.28)*

Dans RPG Records, un petit bouton lecture ouvre la course dans le navigateur, sur le lecteur de tmrpg.com. Dans `/rpgrecs`, c'est « Replay ». Le bouton n'est là que si le replay existe à coup sûr : sur TMX dans le même temps, ou envoyé à tmrpg.com. *(0.18)*

## Annonces

Un seul message annonce un temps pour tous les classements à la fois, par exemple : premier record local et troisième record RPG, avec le gain. Un record égalé est annoncé aussi.

Tout le monde voit le message si le temps entre dans les 100 premiers du serveur ou dans un classement externe. Sinon, seul son auteur le voit.

## Comparer sa course

`/compare`, `/c` ou `/ztrack`. À chaque checkpoint, l'écart avec le record choisi s'affiche dans un petit cadre au-dessus du temps, comme dans XAseco. Le dernier écart reste affiché au départ, jusqu'au premier checkpoint de la course suivante. *(0.12)*

| Écrire | Compare avec |
|---|---|
| `/c next` | Le record juste devant le sien. C'est le choix de départ |
| `/c me` | Son propre meilleur temps dont les temps intermédiaires sont connus, toutes listes confondues |
| `/c me rpg` | Son propre record dans cette liste, et aucun autre. Aussi `/c me dedi` et `/c me local` *(0.53)* |
| `/c 1` | Le premier sur tmrpg.com, ou sur Dedimania si lui seul a des temps intermédiaires |
| `/c rpg 3` | Le troisième sur tmrpg.com |
| `/c dedi 2` | Le deuxième sur Dedimania |
| `/c local 5` | Le cinquième du serveur |
| `/c tmx 1` | Le premier sur TMX |
| `/c off` | Rien |

- `/c` seul ouvre la fenêtre de comparaison : tous les checkpoints, avec le temps de la course, l'écart total et l'écart sur la section.
- Avant le premier checkpoint, elle montre la dernière course du joueur, terminée ou non (« Last run »), puis la course en cours (« Current »). Sans course sur ce circuit, son record (« PB »). La dernière course s'oublie au changement de circuit et à une relance de Warden. *(0.37)*
- Quatre choix y sont en onglets : Next, PB, le premier de `/c 1`, et Off. « Others » ouvre les listes de `/cptms` : un clic sur un joueur le choisit et revient à la comparaison. *(0.37)*
- « Sector gap » y ajoute l'écart sur le dernier secteur, en plus petit à côté de l'écart affiché en course : « +1.20 (+0.15) ». Éteint au départ. `/c sector on` et `/c sector off` font la même chose. *(0.38)* En 0.37, il était toujours affiché, sauf au premier checkpoint.
- L'écart est celui du même numéro de checkpoint, aussi quand le record est sur une autre route. *(0.39)* En 0.37 et 0.38, « ? » le remplaçait.
- La fenêtre se met à jour à chaque checkpoint et suit la page. *(0.25)*
- Le choix reste d'un circuit à l'autre et après une relance de Warden.
- Cliquer sur un record fait la même chose. Un second clic arrête.
- Cliquer sur sa propre ligne prend le record de cette liste. Si ses temps intermédiaires ne sont connus nulle part, Warden le dit et ne met rien à la place. *(0.53)* Avant, il pouvait prendre un autre de ses temps.
- En spectateur, l'écart affiché est celui du pilote suivi, avec le record que l'on a choisi soi-même. *(0.10)*
- « Next » en spectateur donne le record juste devant celui du pilote suivi, ou le dernier s'il n'en a pas, même s'il se compare à un autre. *(0.27)*
- Le panneau Gap History montre les neuf derniers écarts du pilote suivi, voir [Écran et thèmes](ecran.md#panneaux). *(0.37)*

Le classement de tmrpg.com ne donne pas les temps intermédiaires. Warden les cherche ailleurs :

- la même course sur Dedimania ou dans les records locaux ;
- son replay sur tmrpg.com, avec le réglage `replays` *(0.17)* ;
- un replay de TMX dans le même temps, même si le joueur y a un autre compte.

Quand ils n'existent nulle part, Warden le dit.

## Tous les temps intermédiaires

`/cptms` montre les records en lignes et les checkpoints en colonnes. Des boutons changent de classement (RPG et Local) et de vue :

- **Times** : le temps à chaque checkpoint ;
- **Sections** : le temps entre deux checkpoints ;
- **Gaps** : l'écart avec le premier.

Quand le circuit a plusieurs routes connues, une colonne « Route » s'ajoute. Avec une seule route, rien ne change. *(0.37)*

- Des boutons montrent toutes les routes (« All Routes », au départ) ou une seule. Sur une seule route, chaque record garde sa place dans le classement, et la couleur du meilleur temps ne compte que cette route.
- Il y a un bouton pour chaque route prise dans le classement affiché, huit au plus, ou cinq quand Dedi et TMX ont leur bouton. Quand la place manque, ils ne portent que le numéro. `/cptms local route 9` montre les autres.
- Les numéros sont ceux de `/secrecs` : la route 1 est celle du record du monde. Les routes que `/secrecs` n'a pas viennent ensuite, la plus rapide d'abord : personne ne les a finies sur le serveur.
- « ? » : la route de cette course n'est pas connue. Warden la connaît par le parcours qu'il a lu sur le serveur, ou par le replay de TMX ou de tmrpg.com. Elle n'est jamais devinée d'après les temps. Un record Dedimania ou RPG n'a sa route que si la même course, avec les mêmes temps, est connue par là.
- Les « ? » disparaissent peu à peu, tant que quelqu'un joue le circuit : Warden y lit un replay de TMX toutes les cinq minutes, puis un de tmrpg.com si le site est d'accord. Voir [Services externes](services.md#replays-lus-au-fil-du-temps). *(0.39)*
- Sur un circuit qui a plusieurs routes, se comparer à un record RPG lit aussi la sienne. *(0.39)*
- Une course roulée ici peut rester « ? » jusqu'à la fin du circuit, quand Warden lit les derniers parcours.
- **Gaps** ne compare que des courses de la même route : le premier de chaque route montre ses temps, les suivants leur écart avec lui. Une course « ? » n'a pas d'écart, et n'est que dans « All Routes ».

Un clic sur un nom ouvre cette course seule, avec l'écart par rapport à la sienne et un bouton pour s'y comparer. `/cptms rpg 3` y va directement.

Les boutons Dedi et TMX ne sont là que si le circuit n'a pas de records sur tmrpg.com, ou si sa liste n'est pas lue : elle reprend les courses des deux autres. `/dedicptms` et `/cptms tmx` ouvrent toujours leurs classements. *(0.37)*

## Meilleur temps de chaque section

`/secrecs` ou `/s`. Une section est la partie entre deux checkpoints. Le jeu écrit « sector ». Les courses non finies comptent aussi.

- Chaque ligne donne le meilleur temps, son auteur, son propre temps et l'écart.
- La ligne « Ideal time » additionne les meilleurs temps de toutes les sections. Un clic, ou `/s ideal`, ouvre le classement des temps idéaux de chaque joueur. Il faut un temps dans chaque section pour y être. *(0.10)* La colonne « PB gap » donne l'écart entre le record du joueur sur le serveur et son temps idéal. *(0.11)*
- `/s 5` montre tous les joueurs sur la section 5.

Certains circuits laissent le choix de l'ordre des checkpoints. Chaque ordre qui mène à l'arrivée est une route. *(0.29)*

- Chaque route a ses propres meilleurs temps. Le même passage, d'un checkpoint à un autre, ne se compare pas d'une route à l'autre : on n'y arrive pas de la même façon. *(0.38)*
- Tant que deux routes commencent pareil, leurs sections sont communes : un temps compte pour les deux, même si le joueur abandonne avant l'endroit où elles se séparent. *(0.38)*
- La route 1 est celle du record du monde, même si personne ne l'a encore finie sur le serveur. Un nouveau record par une autre route change la route 1. Quand Warden ne connaît pas la route du record, la route 1 est la plus rapide. *(0.35)* Les autres gardent l'ordre où elles ont été trouvées, même si l'une devient plus rapide. *(0.38)*
- `/s` ouvre la route 1, ou la première que quelqu'un a finie. Les boutons « Route 1 », « Route 2 »… ou `/s route 2` montrent les autres. *(0.35)*
- Seul l'ordre compte. Deux chemins différents entre deux mêmes checkpoints donnent la même section, et les raccourcis comptent.
- Seule une course finie crée une route. Une course non finie donne quand même ses temps de section.
- Quand un joueur finit sur une route que `/secrecs` n'avait pas, il le lit dans le chat, avec les spectateurs qui le regardent : « New route found: Route 2 in /secrecs. » Quand elle devient la route 1, le message le dit : « New route found, the fastest: Route 1 in /secrecs. » Rien pour la route du record, qui est déjà dans la liste, ni pour la première route du circuit quand celle du record n'est pas connue. Le message attend que Warden ait lu le parcours, parfois à la fin du circuit. *(0.35)* Un « Reset » n'oublie pas les routes, qui ne sont donc pas annoncées de nouveau. *(0.38)*
- Warden vérifie au moment où un temps peut devenir le meilleur. Il laisse au moins 5 secondes entre deux vérifications : les temps faits entre-temps sont vérifiés ensemble. Plus une vérification arrête le jeu, plus la suivante attend : 17 secondes après un arrêt de 0,1 seconde, une minute après 0,3 seconde. *(0.39)* Si cela arrêtait le jeu trop longtemps (`pause`, `pause_at_finish`), il attend la fin du circuit, où il vérifie tout ce qui reste. D'ici là, quand un joueur bat son meilleur temps depuis le début du circuit, Warden ne vérifie que cette course, ce qui est bien plus court : sa route et ses secrecs de la dernière minute sont dits tout de suite. *(0.48)* Une relance de Warden n'oublie ni les courses finies qui restent à vérifier, ni le temps que prend une vérification sur ce serveur. *(0.39)*
- Un temps que Warden n'a pas pu vérifier, ou d'avant la 0.29, ne compte que là où toutes les routes possibles sont encore pareilles. Ailleurs, `/secrecs` ne le montre pas, mais il n'est pas effacé. Avec une seule route, il compte partout. *(0.38)*

Chacun peut cacher ses propres temps : bouton « Hide » dans `/s 5`, puis « Hidden » et « Restore » pour les rendre. *(0.32)*

Warden écrit au joueur, et à lui seul, quand son temps dans une section est étonnamment rapide. *(0.32)*

- Il le compare au meilleur temps de cette section dans les courses finies : records du serveur, Dedimania, RPG et TMX, quand leurs temps par checkpoint sont connus.
- Sur un circuit qu'il n'a jamais fini, le message dit qu'il a sans doute raté un checkpoint. Sinon, il propose de cacher le temps.
- Rien n'est caché de soi-même. Le message ne vient qu'une fois par section et par circuit.
- Il ne vient plus quand la route du record du monde est connue : « You left the route of the world record. » le remplace. *(0.38)*
- Warden ne dit rien si la meilleure course dont il a les temps est à plus de 10 % du record. Les seuils sont `warn` et `warn_first`.

Warden écrit aussi au joueur quand il prend une autre route que le meilleur temps connu, tous classements confondus : « You left the route of the world record. » *(0.35)*

- La route du record vient de son replay sur TMX, lu une fois, ou de tmrpg.com quand un joueur s'y compare. Si le record a été fait ici, Warden la connaît déjà. Sans replay, ou sans aucun temps connu ailleurs que sur le serveur, il ne dit rien.
- Une seule fois par circuit, même après un `/restart` ou une relance de Warden : ensuite, c'est qu'il le veut. Le message peut revenir une fois quand le circuit est rejoué après un autre. *(0.39)* Avant, il venait à chaque course.
- Il faut deux checkpoints différents : deux checkpoints côte à côte se prennent dans n'importe quel ordre.
- Pour savoir où est le joueur, Warden lit son parcours quand ses temps ne ressemblent plus à ceux du record. Le message peut donc arriver un peu plus tard. Quand il y a trop de parcours à lire (`pause`), il ne vient pas.
- Sur un serveur où `VehicleNetQuality` est à 1, le jeu ne garde que les 36 premières minutes environ de chaque joueur sur un circuit. Ensuite, Warden ne sait plus où ce joueur passe jusqu'au circuit suivant, et le message ne lui vient plus. À 0, cette limite n'a pas été vue. *(0.39)*
- `warn = 0` l'arrête aussi.

Un joueur qui n'a jamais fini le circuit et n'a aucun temps connu, RPG ou Dedimania, lit un autre message : « You may have missed a checkpoint: you left the route of the world record. » *(0.39)*

- Warden lit son parcours après un checkpoint, dès le deuxième, même si ses temps semblent normaux. L'attente entre deux lectures est la même que pour `/secrecs`, pour tout le serveur, et la limite `pause` reste.
- Rien s'il suit une route que quelqu'un a déjà finie, sur le serveur ou dans un replay que Warden a lu : il n'est pas perdu. Il est prévenu s'il quitte aussi celle-là. Une fois prévenu, son parcours n'est plus lu pour cela.
- Lui aussi ne le lit qu'une fois par circuit.

Un joueur qui bat le meilleur temps d'une section le lit dans le chat, lui seul : « New secrec in sector 5: 3.20 (-0.12) ». Rien si la section n'avait encore aucun temps, ni si Warden trouve le temps étonnamment rapide, tant qu'il n'a pas lu où le joueur est passé. *(0.33)* Les spectateurs qui le regardent à cet instant lisent le même message, mais pas en caméra libre. *(0.34)*

Avec plusieurs routes, un temps ne se compare qu'à ceux de la route où est le joueur :

- Le message ne nomme pas la route : c'est toujours celle où le joueur roule. *(0.38)*
- Les messages d'une course viennent dans l'ordre des sections. Quand Warden doit d'abord lire le parcours pour l'une d'elles, les suivantes attendent avec elle. *(0.36)*
- Là où les routes se séparent, Warden lit d'abord où le joueur est passé : le message arrive quelques secondes plus tard, ou jusqu'à deux minutes quand les lectures sont longues *(0.39)*. Il lit aussi son parcours quand son temps est beaucoup trop rapide, *(0.35)* mais pas quand le record du monde est aussi rapide dans cette section. *(0.36)*
- Quand il y a trop de parcours à lire pendant la course (`pause`), le message ne vient que si le temps bat celui de toutes les routes possibles. *(0.35)* C'est pareil pour un joueur resté plus de 36 minutes environ sur le circuit, *(0.36)* mais seulement sur un serveur où `VehicleNetQuality` est à 1. *(0.39)*
- Quand la route du record du monde est connue, Warden compare aussi la course avec lui. Si un temps ne ressemble pas au sien, compte tenu du rythme du joueur, celui-ci est peut-être sur une route que personne ne connaît : le message attend alors que Warden ait lu où il est passé. *(0.37)*
- La section où un joueur prend une route que personne ne connaît peut encore être annoncée à tort, si son temps ressemble à celui de l'autre section, ou quand il y a trop de parcours à lire. *(0.37)*

Le bouton « Sector messages » de `/secrecs` coupe pour soi « New secrec », « You left the route of the world record. » et « You may have missed a checkpoint ». `/s messages off` et `/s messages on` font la même chose. Allumé au départ. Un spectateur suit son propre choix. L'avertissement d'un temps étonnamment rapide et « New route found » restent. Le choix est gardé, et vaut sur tous les serveurs. *(0.39)*

Le MasterAdmin peut repartir de zéro sur un circuit : bouton « Reset » dans `/secrecs`, avec une confirmation. Seules les courses commencées ensuite comptent. Rien n'est effacé, les records ne changent pas, et « Undo reset » remet tous les temps. *(0.33)*

Un modérateur peut cacher un temps avec `/delsec`. Rien n'est jamais supprimé : il voit les temps cachés avec « Hidden » et peut les rendre. Parmi les temps non vérifiés, Warden cache de lui-même ceux qui sont beaucoup trop rapides, une fois que plusieurs joueurs sont d'accord. Les seuils se règlent dans [`[sections]`](reglages.md#sections).

## Meilleur passage à chaque checkpoint *(0.45)*

`/best-cps` ou `/bcp`, et le bouton « Best CPs » au-dessus de « Secrecs ». Là où `/secrecs` donne le temps entre deux checkpoints, cet écran donne le temps depuis le départ : au checkpoint 3, le meilleur temps auquel chaque joueur y est arrivé.

- Les courses non finies comptent, aussi celles en cours et celles d'avant la 0.45. Rien ne s'écrit dans le chat.
- Chaque ligne donne le meilleur temps, son auteur, son propre temps et l'écart. Un clic, ou `/bcp 5`, montre tous les joueurs à ce checkpoint.
- Deux colonnes de plus donnent les temps du record choisi dans `/c`, et l'écart de son propre temps avec lui. Elles n'apparaissent pas sans comparaison, ou quand ses temps par checkpoint ne sont pas connus. Là où l'on sait qu'il a pris une autre route, il n'a pas de temps. *(0.57)*
- Un temps vient toujours d'une seule course. Warden n'additionne pas des sections de courses différentes.
- Les routes sont celles de `/secrecs`, avec les mêmes numéros et les mêmes boutons. Leurs temps sont communs tant qu'elles sont pareilles.
- Là où les routes se séparent, un temps ne s'affiche qu'une fois le parcours lu. Warden ne lit jamais un parcours pendant la course pour ce seul écran : il profite des lectures de `/secrecs`, et lit ce qui manque à la fin du circuit, quand plus personne ne roule.
- « Hide » dans `/bcp 5` cache son propre temps, « Remove » celui de n'importe qui pour un modérateur. « Hidden » et « Restore » le rendent. Rien n'est effacé.
- Les temps cachés sont les mêmes que dans `/secrecs`. Une section cachée dans l'un l'est dans l'autre, et la course ne compte plus ici à partir de cette section.
- « Reset » et « Undo reset » de `/secrecs` valent aussi pour cet écran.

## Rien ne se perd

- Une course en cours continue pendant une relance de Warden.
- Un temps fait pendant l'absence de Warden est repris dans le classement du serveur de jeu.
- Les temps à envoyer à tmrpg.com et à Dedimania attendent sur le disque jusqu'à leur envoi.
