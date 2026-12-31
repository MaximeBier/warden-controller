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
- On ne peut plus ouvrir de fil dans ces salons, qui restent en lecture seule.
- Le propriétaire voit toujours tout.
- Le bot a besoin d'un droit de plus, « Gérer les rôles ». Tant qu'il manque, rien n'est caché et le journal donne la page qui l'accorde.
- Sans ce réglage, tout le monde revoit tous les salons à la relance de Warden.

`silent = true` envoie les arrivées, les records et le chat sans notification : le salon passe seulement en non lu.

## Écrire et agir

- Le propriétaire du bot écrit dans le jeu depuis le salon du chat. Son message arrive avec `[Discord]` et son nom. C'est toujours du texte, jamais une commande. Les messages des autres ne sont pas lus.
- `/thisweek` et `/nextweek` choisissent le [circuit de la semaine](semaine.md), pour le propriétaire seul.

## Emojis *(0.46)*

Le jeu refuse les vrais emojis. Écrits par leur nom, comme `:red_car:`, dans un pseudo ou le chat du jeu, ils s'affichent sur Discord.

Cela marche aussi avec ceux qu'on a ajoutés à ce serveur Discord, fixes ou animés, en respectant les majuscules. Un nouvel emoji est connu dix minutes après, au plus. Ceux d'un autre serveur, ou réservés à un rôle, restent en texte.

## Installer

1. Créer une application sur `https://discord.com/developers/applications`. Dans la page « Bot », prendre le jeton avec « Reset Token ».
2. Ajouter `[discord]` à `warden.toml`, puis relancer Warden.
3. Lancer `deploy/warden-discord-token FICHIER` sur la machine, avec le fichier de `token_file`. Coller le jeton : il ne s'affiche pas. Le script donne ensuite la page qui ajoute le bot au serveur Discord.

Le jeton ne doit être écrit nulle part ailleurs. Le bot peut voir, écrire et créer des salons. Avec `roles`, il gère aussi les rôles placés sous le sien. Rien de plus.

Si Discord refuse le droit de lire les messages, activer « Message Content Intent » dans la page « Bot », puis relancer Warden.
