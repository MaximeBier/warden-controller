# Installation et mises à jour

## Installer

Il faut une machine Linux et un serveur TrackMania Forever dédié. Un seul contrôleur à la fois doit s'occuper d'un serveur de jeu.

1. Prendre le programme construit par GitHub, `warden-linux-x86_64`, ou le construire avec `cargo build --release`.
2. Copier `warden.example.toml` en `warden.toml` et le remplir. Voir [Réglages](reglages.md).
3. `warden check`
4. Facultatif : `warden import sauvegarde.sql` reprend une base XAseco ou PyXaseco.
5. Installer `deploy/warden.service` pour systemd. Il relance Warden après un arrêt, ce dont `/w relaunch` a besoin, et rend le chat au serveur de jeu après une panne.

Garder `VehicleNetQuality` à 0 sur le serveur de jeu, avec la méthode `SetVehicleNetQuality`. À 1, il note des positions plus détaillées : les lire arrête le jeu plus longtemps, et il cesse de noter le parcours d'un joueur après 36 minutes sur un circuit. Aucun fichier ne garde ce choix : le vérifier après un redémarrage du jeu. Voir [Records et comparaison](records.md#meilleur-temps-de-chaque-section).

Les ports XML-RPC du serveur de jeu et la base ne doivent jamais être ouverts sur Internet.

## Commandes du programme

| Commande | Effet |
|---|---|
| `warden` ou `warden run` | S'occupe des serveurs |
| `warden check` | Vérifie la configuration |
| `warden import FICHIER` | Reprend une base XAseco ou PyXaseco, sauvegardée depuis MySQL |
| `warden visits FICHIER SERVEUR` | Reprend le nombre de visites de chacun sur un serveur avant Warden, depuis la même sauvegarde. `SERVEUR` est sa clé (`key`) *(0.50)* |
| `warden blacklist FICHIER` | Importe une liste noire partagée, et dit quels joueurs connus elle bloque |
| `warden stars FICHIER` | Importe les étoiles des circuits, une ligne `uid;étoiles` par circuit |
| `warden numbers FICHIER` | Importe les numéros TMX des circuits, une ligne `uid;numéro` par circuit, pour ceux qui n'en ont pas. Avec [`player_pages`](reglages.md#tmrpg), un circuit sans numéro n'est reconnu que par son nom : la page de chaque joueur est donc relue ensuite, au prochain circuit ou à sa prochaine arrivée *(0.52)* |
| `warden routes REPLAY CIRCUIT` | Montre la route des courses finies qu'il trouve dans un replay fait par `SaveCurrentReplay`. Avec `save` à la fin, il les garde pour `/secrecs` et `/cptms`, sans changer aucun temps *(0.39)* |
| `warden free-chat` | Rend le chat au serveur de jeu, après un arrêt brutal |

`--config FICHIER` choisit un autre fichier que `warden.toml`. Arrêter Warden avant un import. `warden routes`, `warden visits` et `warden numbers` peuvent servir pendant qu'il tourne, dans la même version.

L'import reprend les joueurs, circuits, records, courses, sections, votes et temps de jeu. Il peut être refait avec une sauvegarde plus récente : seul ce qui manque est ajouté.

`warden visits` lit les visites comptées par le plugin Records Eyepiece, et rien d'autre. Les joueurs doivent déjà être dans la base. Relancé, il n'ajoute rien : le plus grand nombre est gardé.

## Mettre à jour

1. Lire la page [Versions](versions.md) : certaines demandent une ligne de plus dans `warden.toml`.
2. Copier la base, `warden.toml` et `discord.json`. La copie de la base est obligatoire quand son numéro change.
3. Remplacer le programme.
4. `warden check`, puis relancer le service.

La base se met à niveau au premier démarrage. Le jeu continue pendant la relance et les courses en cours ne sont pas perdues.

## Revenir en arrière

Remettre le programme d'avant suffit quand le numéro de base ne change pas (voir le tableau des [versions](versions.md)). Retirer d'abord les réglages que cette version ne connaît pas. Quand le numéro de base change, remettre aussi la copie de la base : les temps faits depuis sont perdus. La page [Versions](versions.md) donne parfois des lignes SQL qui évitent cette perte.

## Sauvegardes

- Avec `backups`, une copie complète de la base est faite chaque jour, et les plus anciennes sont supprimées.
- `deploy/Save-Warden.ps1` rapporte chaque jour la dernière copie sur un ordinateur Windows. *(0.2)* Il utilise une clé SSH limitée à `deploy/warden-backup`, qui ne peut rien faire d'autre.

## Journal du programme

Les faits principaux vont dans le journal du service. Le détail va dans `logs/warden.log`, à côté de la base. Les lignes qui commencent par `slow:` sont des étapes trop longues. Les mots de passe, les messages privés et le texte du chat n'y sont jamais.

Pour changer le détail sans relancer : modifier `level` dans `[log]`, puis envoyer le signal `HUP` au programme.
