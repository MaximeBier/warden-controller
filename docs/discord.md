# Discord

Un bot raconte dans un serveur Discord ce qui se passe en jeu. *(0.6)* Il est éteint tant que `[discord]` n'est pas dans `warden.toml`. Le jeu n'attend jamais Discord.

## Salons

Chaque serveur de jeu a sa catégorie *(0.9)*, avec trois salons :

| Salon | Contenu |
|---|---|
| `joins` | Arrivées |
| `records` | Records personnels |
| `chat` | Chat du jeu |

Un quatrième salon, `logs`, est commun à tous et visible par le propriétaire seul. Il reçoit le reste : commandes, votes, problèmes. Le propriétaire y est appelé seulement quand il doit payer un [prix de la semaine](semaine.md) à la main. *(0.42)*

- Warden crée les salons. On peut ensuite les renommer et les déplacer.
- Un salon supprimé revient au démarrage suivant de Warden.
- Le nom des salons finit par la `key` du serveur, par exemple `chat-rpg`.
- La catégorie porte le nom du serveur, ou celui de `plain_name`. *(0.10)*

## Qui voit quoi

Le réglage `discord` de chaque serveur :

| Valeur | Effet |
|---|---|
| `all` | Tout le monde lit les trois salons. Choix de départ d'un serveur ouvert |
| `records` | Seul le salon des records existe |
| `hidden` | Aucun salon public, tout va dans `logs`. Choix de départ d'un serveur de membres |

## Choisir ses serveurs

*(0.15)* Avec `roles = true`, un salon `roles`, visible par tous, porte un bouton par serveur. Le bouton montre les salons de ce serveur, ou les cache si on le presse à nouveau.

- Le message prévient que ces salons sont très actifs, et comment les rendre silencieux.
- Sans aucun rôle, on voit tout le reste du Discord. Seuls les salons des serveurs de jeu sont cachés, avec leur catégorie.
- Warden crée un rôle par serveur. Ces rôles ne donnent aucun autre droit, et Warden n'en donne pas d'autre.
- On ne peut plus ouvrir de fil dans ces salons. Ils restent en lecture seule, sauf le chat avec [`members_write`](#écrire-dans-le-jeu).
- Le propriétaire voit toujours tout.
- Le bot a besoin d'un droit de plus, « Gérer les rôles ». Tant qu'il manque, rien n'est caché et le journal donne la page qui l'accorde.
- Sans ce réglage, tout le monde revoit tous les salons à la relance de Warden.

### Être mentionné pour le circuit de la semaine

*(0.50)* Avec `track_of_the_week = true`, en plus de `roles`, Warden crée un salon `track-of-the-week` et un rôle « Track of the Week ».

- Tout le monde lit ce salon, avec ou sans le rôle. Seuls le propriétaire et Warden y écrivent.
- Un bouton de plus dans le salon `roles` donne le rôle ou le reprend. Il sert seulement à être mentionné et ne donne aucun droit.
- Un salon ou un rôle de ce nom déjà présent est repris. Le salon passe en lecture seule. Un rôle qui donne des droits, ou placé au-dessus de celui du bot, est laissé tel quel, et Warden crée le sien.
- Les membres ne peuvent pas mentionner ce rôle, sauf si @everyone a le droit Discord de mentionner tous les rôles. Le journal prévient dans ce cas.
- Sans ce réglage, le bouton disparaît. Le salon et le rôle restent.

*(0.54)* Au [changement de semaine](semaine.md), Warden y annonce le nouveau circuit, en mentionnant ce rôle et personne d'autre :

- les deux premiers de la semaine finie, sauf si personne n'a roulé ;
- le circuit, avec un lien vers sa page sur tmrpg.com, ou sur TMX si tmrpg.com ne l'a pas ;
- le début et la fin, que Discord montre à chacun dans son fuseau horaire ;
- les prix de la semaine, s'il y en a : ceux de `weekly_prizes`, ou ceux choisis avec `/weekprizes` *(0.57)* ;
- *(0.56)* une invitation à envoyer ses idées de circuits au propriétaire du bot. Il est nommé, sans recevoir de notification.

Chaque serveur ouvert qui a un circuit de la semaine a son message, une seule fois. Si Warden ou Discord était arrêté, il part en retard, tant que la semaine n'est pas finie. La semaine en cours quand ce réglage arrive n'est pas annoncée. Un changement avec `/thisweek` ou `/weekprizes` après le message ne le corrige pas.

Le rôle devient mentionnable par tous un instant, le temps de l'envoi : sans cela, il faudrait donner au bot le droit de mentionner @everyone. `announce_week = false` éteint l'annonce.

`silent = true` envoie les arrivées, les records et le chat sans notification : le salon passe seulement en non lu.

## Écrire dans le jeu

Le propriétaire du bot écrit dans le jeu depuis le salon du chat. Avec `members_write = true`, tous ceux qui voient ce salon le font aussi. *(0.47)* Sinon, les messages des autres ne sont pas lus.

- Le message arrive avec `[Discord]` et le nom que la personne a sur Discord. Un membre ne peut pas passer pour un joueur, ni pour Warden.
- C'est toujours du texte, jamais une commande. Les codes `$`, dans le message ou le nom, s'écrivent sans agir.
- 300 caractères au plus, sur une ligne. Chaque membre envoie au plus 5 messages en 10 secondes. Les robots ne sont pas lus.
- Un membre refusé lit pourquoi dans le salon.
- Le salon d'un serveur `hidden` n'existe pas : personne n'y écrit.
- Seul le salon du chat s'ouvre, et ceux qui ne le voyaient pas ne le voient toujours pas. Le bot a besoin du droit « Gérer les rôles », comme pour `roles`.

Pour faire taire quelqu'un, l'exclure temporairement sur Discord (« Exclure temporairement ») : il lit encore, mais n'écrit plus. `/mute` et `/ban` n'agissent que dans le jeu, car Warden ne sait pas quel joueur est derrière un compte Discord.

## Commandes

Ces commandes du bot sont réservées à son propriétaire. Discord ne les montre qu'aux administrateurs, et Warden vérifie à chaque fois qui demande. Lui seul lit la réponse. Quand il y a plusieurs serveurs, Discord demande lequel.

| Commande | Effet | Depuis |
|---|---|---|
| `/thisweek`, `/nextweek` | Choisissent le [circuit de la semaine](semaine.md) | 0.6 |
| `/next` | Passe au circuit suivant | 0.47 |
| `/restart` | Recommence le circuit | 0.47 |
| `/kick` | Expulse un joueur, choisi dans la liste de ceux qui sont là, avec une raison facultative | 0.47 |
| `/relaunch` | Relance Warden pour tous les serveurs, pas le jeu | 0.47 |

- `/next` et `/restart` demandent d'abord confirmation s'il y a des joueurs, `/relaunch` toujours. Le bouton sert une fois, pendant une minute.
- Chaque commande est notée dans `/logs`, avec « (Discord) ».

## Emojis *(0.46)*

Le jeu refuse les vrais emojis. Écrits par leur nom, comme `:red_car:`, dans un pseudo ou le chat du jeu, ils s'affichent sur Discord.

Cela marche aussi avec ceux qu'on a ajoutés à ce serveur Discord, fixes ou animés, en respectant les majuscules. Un nouvel emoji est connu dix minutes après, au plus. Ceux d'un autre serveur, ou réservés à un rôle, restent en texte.

## Installer

1. Créer une application sur `https://discord.com/developers/applications`. Dans la page « Bot », prendre le jeton avec « Reset Token ».
2. Ajouter `[discord]` à `warden.toml`, puis relancer Warden.
3. Lancer `deploy/warden-discord-token FICHIER` sur la machine, avec le fichier de `token_file`. Coller le jeton : il ne s'affiche pas. Le script donne ensuite la page qui ajoute le bot au serveur Discord.

Le jeton ne doit être écrit nulle part ailleurs. Le bot peut voir, écrire et créer des salons. Avec `roles`, ou `members_write`, il gère aussi les rôles placés sous le sien. Rien de plus.

Si Discord refuse le droit de lire les messages, activer « Message Content Intent » dans la page « Bot », puis relancer Warden.
