# Différences avec XAseco et PyXaseco

Les commandes habituelles gardent leur nom, et le premier thème reprend l'aspect de XAseco.

## Ce qui est nouveau

- Comparer sa course en direct avec n'importe quel record, RPG compris, six façons de montrer l'écart, et un panneau des dix derniers secteurs.
- Un seul tableau pour tous les temps intermédiaires, quel que soit leur nombre.
- Meilleurs temps de section avec les courses non finies, pour chaque route du circuit, et classement des temps idéaux.
- Chaque joueur déplace, agrandit et cache ses panneaux, et choisit son thème.
- Une course en cours continue pendant une relance du contrôleur.
- Plusieurs serveurs dans un seul programme, avec les mêmes joueurs, rangs et records.
- Circuit de la semaine, menu de statistiques, bot Discord, tableau de bord privé.

## Ce qui marche autrement

| Sujet | XAseco | Warden |
|---|---|---|
| Fin du circuit | Limite de temps | Pas de fin par défaut, limite et prolongation facultatives |
| File | Un circuit joué récemment est refusé | N'importe quel circuit, à tout moment |
| Rang moyen | Un circuit non fini compte comme une mauvaise place | Il ne compte pas, et le nombre de circuits est affiché |
| `/skip` | Selon les plugins | Toujours un vote. `/next` passe tout de suite |
| `/admin` | Obligatoire | Facultatif |
| Rangs | Des droits à la carte dans des fichiers | Quatre rangs, avec des droits fixes |
| `/cps` | Active les temps intermédiaires | Remplacé par `/compare` |
| Base | MySQL | SQLite, un seul fichier |
| Extensions | Plugins PHP ou Python | Aucune : tout est dans le programme |

## Reprendre sa base

`warden import` lit une sauvegarde MySQL de XAseco ou de PyXaseco. Voir [Installation](installation.md#commandes-du-programme).
