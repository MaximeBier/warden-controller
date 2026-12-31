# Écran et thèmes

Chaque joueur règle son écran. Ses choix sont gardés d'une visite à l'autre et valent sur tous les serveurs de Warden.

## Panneaux

| Panneau | Contenu | Au départ |
|---|---|---|
| Current Track | Nom, auteur et durée du circuit | Montré |
| Best times | Son record, et les meilleurs de Dedimania, TMX et tmrpg.com. La ligne « Clear » donne le temps qui valide le circuit, en vert quand c'est fait *(0.51)*, voir [Circuits validés](circuits.md#circuits-validés-051) | Montré |
| Best CPs | Bouton qui ouvre `/best-cps`, juste au-dessus de Secrecs. Au départ, il prend la place et la taille choisies pour Secrecs, et reste caché si Secrecs l'est *(0.45)* | Montré |
| Secrecs | Bouton qui ouvre `/secrecs`, au-dessus de Best times. Un panneau à part *(0.37)* | Montré |
| Time left | Temps qui reste sur le circuit, en heures, minutes et secondes *(0.13)*, sous ManiaKarma. Absent sans limite de temps, et les listes remontent *(0.12)* | Montré |
| ManiaKarma | Note du circuit et boutons pour voter | Montré |
| Local Records | Records du serveur | Montré |
| RPG Records | Records de tmrpg.com, avec les étoiles. Laisse la place à Dedimania si le circuit n'est pas sur tmrpg.com | Montré |
| Dedi Records | Records de Dedimania | Caché |
| TMX Records | Records de TMX | Caché |
| CP Live | Où en est chaque pilote. En spectateur, un clic suit un pilote. Sa croix le cache, comme dans `/w edit`, et `/w live` ou `/cplive` le remet *(0.36)* | Montré |
| Gap History | En spectateur, les neuf derniers checkpoints de la course regardée, pour laisser libre la ligne où l'on écrit dans le chat (dix jusqu'à la 0.38) : le temps, l'écart total avec le record choisi dans `/c`, puis l'écart sur le secteur. Sa croix le cache, `/w gaps` le remet. S'appelait Sectors Live et montrait le temps des secteurs *(0.37)* | Montré en spectateur, jamais en jouant |
| Server switch | Les autres serveurs publics de Warden, avec le nombre de joueurs connectés, spectateurs compris. Un clic y emmène *(0.36)* | Montré s'il y a un autre serveur public |
| Checkpoint | Numéro du checkpoint | Montré |
| Compared time | Écart avec le record choisi. « Sector gap », dans `/c`, met à côté l'écart sur le dernier secteur *(0.38)* | Montré |
| Buttons | En haut à gauche : Warden ouvre `/w`, Help ouvre `/help`, Edit HUD déplace les panneaux *(0.16, « Edit » avant la 0.39)*. Un quatrième bouton ouvre le Discord, si `invite` est réglé *(0.29)* | Montré |
| Track of the Week | Le [circuit de la semaine](semaine.md) : son nom, le temps qui reste et le prix du premier, sous Server switch. Un clic ouvre `/week` *(0.46)* | Montré s'il y a un circuit de la semaine |
| Server tiles | Visiteurs, circuits, joueurs, spectateurs, heure. Sous Server switch et Track of the Week, ou sous les boutons quand ils ne sont pas là *(0.37)* | Caché |
| Server name | Nom du serveur | Caché |
| Vote | Vote en cours | Pendant un vote |
| Admin | Boutons sous le chat | Pour les joueurs avec un rang |

Les listes de records montrent les trois premiers, sa ligne avec celles juste au-dessus et juste en dessous, et la dernière place. *(0.11)* Les places restantes vont aux joueurs connectés, les plus proches d'abord, puis aux autres lignes autour de la sienne. Un point vert à gauche de la ligne signale les joueurs connectés, sauf pour TMX. La flèche rouge du record comparé prend sa place. *(0.30)* Un trait marque les places qui manquent entre deux lignes. *(0.11)* Dedi Records et TMX Records sont des panneaux à part depuis la 0.3. Checkpoint et Compared time se règlent séparément. *(0.10)*

## Passer d'un serveur à l'autre

Le panneau Server switch est sous les boutons *(0.36)*, avec Track of the Week *(0.46)* puis les Server tiles juste en dessous. Ils remontent quand il est fermé ou qu'aucun autre serveur ne répond, et le suivent quand il est déplacé. *(0.37)*

- Il montre une ligne pour chaque autre serveur de Warden avec `access = "open"`. Un serveur de membres n'y est jamais, mais ses joueurs voient les serveurs publics.
- Un clic quitte le serveur et rejoint l'autre. Si le joueur a passé un checkpoint dans sa course, une fenêtre demande d'abord confirmation, car la course est perdue.
- Un serveur dont toutes les places de pilote sont prises montre « Full », sans lien. Un serveur arrêté disparaît.
- Le nombre de joueurs change toutes les cinq secondes au plus.
- La croix ferme le panneau, et Warden s'en souvient. `/w switch` le remet.

Le nom est celui du serveur dans le jeu, avec ses couleurs et son écriture. Quand les serveurs changent de couleurs, le panneau change en même temps qu'eux, à une ou deux secondes près.

## Déplacer et agrandir

`/w edit` ouvre l'édition. *(0.2)*

1. Cliquer sur un panneau.
2. Cliquer une case de la grille pour le placer. Les flèches le déplacent d'un petit pas.
3. Régler sa taille. Pour les listes, la largeur et le nombre de lignes aussi. *(0.3)*
4. Finir avec « Done ». *(0.10)*

### Lier des panneaux *(0.37)*

Des panneaux liés se suivent de haut en bas : quand l'un est plus court ou disparaît, ceux du dessous remontent. Au départ, les listes de records sont liées, et Track of the Week puis les Server tiles à Server switch. Une ligne verte marque chaque groupe.

- Quand un panneau est choisi, « Attach here » s'affiche sous ceux qu'il peut suivre. Un clic le lie, même au milieu d'un groupe.
- Déplacer le premier d'un groupe déplace tout le groupe. Déplacer un autre le sort du groupe. Les flèches déplacent toujours le groupe entier.
- Un groupe trop haut pour l'écran continue dans une colonne à côté.
- Checkpoint, Compared time, Vote et Admin ne se lient pas.
- « Reset » remet un panneau à sa place habituelle, avec ceux qu'il suit d'habitude s'ils y sont encore.
- Une liste déplacée avant la 0.37 reste seule, où elle était.

« Reset » remet le panneau choisi. « Reset all » les remet tous, après avoir montré la liste de ceux qui changent. *(0.10)* Une liste permet d'ajouter ou d'enlever chaque panneau, ou de le [cacher en roulant](#cacher-en-roulant-041). Celui des votes ne peut pas être caché.

`F7` cache tout, puis remet tout.

### Cacher en roulant *(0.41)*

Les panneaux et le chat peuvent disparaître pendant la course et revenir à l'arrêt. Personne n'est concerné sans l'avoir demandé.

- **Tous les panneaux** : la ligne « Hide panels while driving » de `/w`, le bouton « All panels » de la fenêtre centrale de `/w edit`, ou `/w driving`. Tous partent, Checkpoint et Compared time compris.
- **Un seul panneau** : dans `/w edit`, chaque panneau choisi a sa ligne « While you drive ». « Same as all » suit le réglage de tous, « Shown » le garde toujours, « Hidden » le cache toujours en roulant. Le choix d'un panneau gagne sur celui de tous : on peut tout cacher sauf le compteur. `/w` compte ces exceptions : « On, except 1 ».
- **Le chat** a son réglage à part, car il est dessiné par le jeu : « Hide chat while driving » dans `/w`, « Chat » dans la fenêtre centrale de `/w edit`, ou `/w chat`. Le joueur ne peut rien écrire pendant ce temps. Les messages reçus sont là quand le chat revient. La [croix du chat](#cacher-le-chat-041) fait la même chose.
- **Dans la liste** de `/w edit`, un clic sur un nom passe d'un état au suivant : affiché (carré vert), caché en roulant (jaune), désactivé (rouge), puis de nouveau affiché. Le chat aussi *(0.44 ; avant, un clic ne faisait qu'ajouter ou enlever)*. Le carré montre ce qui se passe vraiment, réglage de tous compris. Gap History, qui n'est là qu'en spectateur, n'a pas d'état jaune. Un choix fait ainsi gagne sur celui de tous ; s'il dit la même chose, le panneau continue de suivre celui de tous.
- Ils partent au premier checkpoint franchi, jamais au départ, même si le joueur y reste longtemps *(0.44 ; avant, 4 à 5 secondes après un restart)*. Sans checkpoint sur le circuit, rien ne se cache.
- Ils reviennent à l'arrivée, au restart, en spectateur, à la fin du circuit et dans `/w edit`.
- `F7` en roulant les montre jusqu'au prochain départ. Un second appui cache tout, comme d'habitude.
- Les autres panneaux ne bougent pas. Vote reste toujours, et Gap History n'est là qu'en spectateur.
- « Reset all » oublie les choix des panneaux un par un, pas celui de tous. Il remet aussi le chat, qu'il soit caché en roulant ou désactivé *(0.46)*.
- La liste des temps que le jeu affiche à chaque checkpoint, entre le chrono et la vitesse, part avec « All panels » *(0.44)*.
- La bulle « Prev / Best », la position (« 4 / 4 »), le chrono et la vitesse sont dessinés par le jeu et restent.

### Cacher le chat *(0.41)*

Une petite croix, la même que celle de CP Live, est juste au-dessus du « + » du jeu, en bas à gauche. Chaque clic passe à l'état suivant, comme dans la liste de `/w edit` *(0.46 ; avant, elle cachait le chat pour de bon au premier clic)* :

- **Affiché**.
- **Caché en roulant** : le chat part au premier checkpoint et revient à l'arrêt. Un message, que seul le joueur voit, le prévient.
- **Désactivé** : le chat est caché tout de suite et pour de bon. « Show chat » prend la place de la croix et le remet.

C'est le même réglage que « Chat » dans la liste de `/w edit`, que « Hide chat while driving » dans `/w` et que `/w chat`. « Reset all » remet le chat à « affiché ».

La croix reste en roulant, même sans le chat. Elle ne part qu'avec `F7`, ou en roulant quand tous les panneaux se cachent. *(0.44 ; avant, elle n'était là que dans `/w edit`)*

## La fenêtre `/w`

Elle réunit ces choix : cacher les panneaux, les déplacer, les cacher en roulant *(0.41)*, thème, et une ligne « On » ou « Off » pour chaque panneau facultatif. On y trouve aussi les raccourcis, la fenêtre de bienvenue et le lien du Discord *(0.26)*.

## Thèmes

La ligne « Theme » de la fenêtre `/w`, ou `/w theme`, ouvre la liste, qui reste ouverte pour comparer. *(0.21)* `/w theme smoke` choisit tout de suite. `/w style` fait la même chose. *(0.4)*

| Thème | Aspect |
|---|---|
| classic | Celui de XAseco, avec les fonds du jeu. C'est celui de départ |
| smoke | Gris sombre et doré |
| veil | Noir et turquoise. Sans fond derrière Checkpoint et Best times *(0.11)* |
| midnight | Bleu nuit et vert clair |
| parchment | Papier dessiné, avec des icônes à l'encre. Pour tous les joueurs *(0.36)*, si `theme_pictures` est réglé |

Les images de Parchment, environ 1 Mo, sont lues par le jeu de chaque joueur, une seule fois : il les garde ensuite. Elles peuvent mettre 10 à 40 secondes à apparaître la première fois. Sans elles, par exemple si le jeu ne télécharge rien, les panneaux restent lisibles sur un fond uni couleur papier, mais sans leurs icônes : mieux vaut alors un autre thème.

Dans les thèmes sombres, un bouton a une barre de couleur à gauche, et chaque case cliquable d'une liste a un trait dessous. *(0.11)*

Un thème ne change jamais les couleurs d'un pseudo, d'un nom de circuit ou de serveur. Un nom sans couleur prend celle du texte. Sur Parchment, un nom clair a une ombre pour rester lisible. *(0.22)*

## Fenêtres

- La flèche en haut revient à la fenêtre d'avant.
- Un nom de joueur ouvre sa fiche, un circuit le met dans la file ou ouvre sa fiche.
- Trois touches servent partout : `F5` vote oui, `F6` vote non, `F7` cache les panneaux.
- `/w shortcuts` donne le nom court de chaque commande.
