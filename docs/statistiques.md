# Statistiques

`/stats` ouvre un menu de plus de quarante pages, rangées en cinq sujets. `/stats` suivi d'un login ou d'un nom ouvre la fiche d'un joueur.

- Deux onglets : « This server » et « All servers ». *(0.7)* La fiche d'un joueur a aussi un onglet par serveur. *(0.10)*
- En bas de la fiche, ses points et son rang sur tmrpg.com, pour chaque serveur qui a le réglage `ranking`. *(0.27)*
- Certaines pages se limitent à 7 ou 30 jours.
- Une page sans rien à montrer n'apparaît pas dans le menu.
- Les listes s'arrêtent à 100 lignes.

Les visites sont comptées depuis l'arrivée de Warden. Les temps de jeu et les courses importés de XAseco sont repris.

## You

| Page | Contenu |
|---|---|
| Overview | Résumé de sa fiche |
| Tracks played | Circuits les plus joués (`/played`) |
| Records | Ses records, locaux ou RPG |
| Close to 1st | Ses circuits, du plus petit au plus grand écart avec le premier |
| Never finished | Circuits commencés mais jamais finis |
| Progress | Temps gagné entre sa première arrivée et son record, par circuit |
| Last finishes | Dernières arrivées |
| Give ups | Abandons |
| Days played | Jours de présence, et plus longue suite de jours |
| Rivals | Joueurs avec qui on partage le plus de circuits, et qui est devant |

## Players

| Page | Contenu |
|---|---|
| Most active | Temps de présence (`/active`) |
| Average rank | Meilleurs rangs moyens (`/top100`) |
| Top 3 records | Places dans les trois premiers (`/topsums`) |
| Records | Nombre de records (`/toprecs`) |
| Sector records | Meilleurs temps de section |
| Finishes | Nombre d'arrivées |
| Tracks finished | Nombre de circuits finis |
| 1st places taken | Premières places prises |
| Own bests beaten | Records personnels battus |
| Success rate | Part des courses finies |
| Longest on a track | Plus long temps sur un seul circuit |
| Days played | Jours de présence |
| Longest visits | Plus longues visites |
| Votes | Votes de karma |
| Last visits | Dernières visites |
| New players | Nouveaux joueurs |

## Tracks

| Page | Contenu |
|---|---|
| Most played | Temps passé (`/topplayed`) |
| Most finished | Nombre d'arrivées |
| Hardest | Circuits où la part de courses finies est la plus faible |
| Never finished | Circuits que personne n'a finis |
| Karma | Mieux et moins bien notés |
| Most disputed | Premières places qui ont le plus changé |
| Record age | Premières places les plus anciennes ou les plus récentes |
| Lead of the 1st | Avance du premier sur le deuxième |
| By stars | Circuits par nombre d'étoiles. Compte aussi ceux finis sur tmrpg.com *(0.10)* |
| Authors | Auteurs |

## This track

| Page | Contenu |
|---|---|
| Track info | Fiche du circuit (`/map`) |
| 1st place history | Suite des premières places |
| Finishes | Arrivées par joueur |
| Time spent | Temps passé par joueur |
| Your finishes | Ses arrivées |
| Give ups by CP | Où les joueurs abandonnent |
| Sector records | Meilleurs temps de section (`/secrecs`), sur toutes les routes. Une section commune à plusieurs routes compte une fois *(0.38)* |

## Server

| Page | Contenu |
|---|---|
| Totals | Chiffres du serveur |
| By day | Par jour ou par mois |
| By hour | Par heure ou par jour de la semaine |
| Latest 1st places | Dernières premières places |

## Rang moyen

`/avg` et `/top100` *(0.2)* font la moyenne de ses rangs sur les circuits finis. Il faut en avoir fini trois pour être classé. Un circuit non fini ne compte pas, à la différence de XAseco : le nombre de circuits est donc écrit à côté.

Avec le réglage `ranking` *(0.17)*, la partie RPG vient du classement de tmrpg.com, qui connaît tous les circuits : place, score, rang moyen et circuits finis.

## Listes RPG

`/topsums rpg` et `/toprecs rpg` comptent tous les joueurs de tmrpg.com, même ceux qui ne sont jamais venus ici. *(0.31)*

- `/toprecs rpg` reprend les nombres du site, avec `ranking`.
- Le reste est compté sur les circuits dont le classement a été lu. Le titre dit combien.
- Sur un serveur sans `ranking`, `/top100` et `/avg` font de même.
