# Discord

Un bot raconte dans un serveur Discord ce qui se passe en jeu. *(0.6)* Il est éteint tant que `[discord]` n'est pas dans `warden.toml`. Le jeu n'attend jamais Discord.

## Salons

Chaque serveur de jeu a sa catégorie *(0.9)*, avec trois salons :

| Salon | Contenu |
|---|---|
| `joins` | Arrivées |
| `records` | Records personnels |
| `chat` | Chat du jeu |

Un quatrième salon, `logs`, est commun à tous et visible par le propriétaire seul. Il reçoit le reste : commandes, votes, problèmes.

- Warden crée les salons. On peut ensuite les renommer et les déplacer.
- Un salon supprimé revient au démarrage suivant de Warden.
- Le nom des salons finit par la `key` du serveur, par exemple `chat-rpg`.
- La catégorie porte le nom du serveur, ou celui de `discord_name`. *(0.10)*

## Qui voit quoi

Le réglage `discord` de chaque serveur :

| Valeur | Effet |
|---|---|
| `all` | Tout le monde lit les trois salons. Choix de départ d'un serveur ouvert |
| `records` | Seul le salon des records existe |
| `hidden` | Aucun salon public, tout va dans `logs`. Choix de départ d'un serveur de membres |

## Écrire et agir

- Le propriétaire du bot écrit dans le jeu depuis le salon du chat. Son message arrive avec `[Discord]` et son nom. C'est toujours du texte, jamais une commande. Les messages des autres ne sont pas lus.
- `/thisweek` et `/nextweek` choisissent le [circuit de la semaine](semaine.md), pour le propriétaire seul.

## Installer

1. Créer une application sur `https://discord.com/developers/applications`. Dans la page « Bot », prendre le jeton avec « Reset Token ».
2. Ajouter `[discord]` à `warden.toml`, puis relancer Warden.
3. Lancer `deploy/warden-discord-token FICHIER` sur la machine, avec le fichier de `token_file`. Coller le jeton : il ne s'affiche pas. Le script donne ensuite la page qui ajoute le bot au serveur Discord.

Le jeton ne doit être écrit nulle part ailleurs. Le bot peut voir, écrire et créer des salons, rien de plus.

Si Discord refuse le droit de lire les messages, activer « Message Content Intent » dans la page « Bot », puis relancer Warden.
