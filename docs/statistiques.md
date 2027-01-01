# Statistiques

`/stats` ouvre un menu de plus de quarante pages, rangées en cinq sujets. `/stats` suivi d'un login ou d'un nom ouvre la fiche d'un joueur.

- Deux onglets : « This server » et « All servers ». *(0.7)* La fiche d'un joueur a aussi un onglet par serveur. *(0.10)*
- La fiche d'un joueur donne son nombre de visites. Un « - » veut dire qu'aucune n'est connue, comme pour un joueur venu seulement avant Warden, si ces visites n'ont pas été reprises. *(0.49)*
- En bas de la fiche, ses points et son rang sur tmrpg.com, pour chaque serveur qui a le réglage `ranking`. *(0.27)*
- Certaines pages se limitent à 7 ou 30 jours.
- Une page sans rien à montrer n'apparaît pas dans le menu.
- Les listes s'arrêtent à 100 lignes.

Les visites sont comptées depuis l'arrivée de Warden, une à chaque connexion. Celles d'avant peuvent être reprises avec [`warden visits`](installation.md#commandes-du-programme) *(0.50)* : seul leur nombre est connu, pas leurs dates. Une relance de Warden de moins de 10 minutes n'en ajoute pas. Les temps de jeu et les courses importés de XAseco sont repris.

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
| Give-ups | Abandons |
| Days played | Jours de présence, et plus longue suite de jours |
| Rivals | Joueurs avec qui on partage le plus de circuits, et qui est devant |

## Players

| Page | Contenu |
|---|---|
| Most active | Temps de présence et nombre de visites (`/active`) *(0.49)* |
| Leaderboard | Classement des joueurs (`/leaderboard`), voir [plus bas](#classement-des-joueurs-047) |
| Sector records | Meilleurs temps de section |
| Finishes | Nombre d'arrivées |
| Tracks finished | Nombre de circuits finis |
| 1st places taken | Premières places prises |
| PBs beaten | Records personnels battus |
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
| 1st place lead | Avance du premier sur le deuxième |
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
| Give-ups by CP | Où les joueurs abandonnent |
| Sector records | Meilleurs temps de section (`/secrecs`), sur toutes les routes. Une section commune à plusieurs routes compte une fois *(0.38)* |

## Server

| Page | Contenu |
|---|---|
| Totals | Chiffres du serveur, dont le nombre de visites et depuis quand Warden les compte *(0.49)* |
| By day | Par jour ou par mois |
| By hour | Par heure ou par jour de la semaine |
| Latest 1st places | Dernières premières places |

## Classement des joueurs *(0.47)*

`/leaderboard`, ou `/lb`, réunit sur une page ce que `/top100`, `/topsums` et `/toprecs` montraient à part. Ces commandes ouvrent la même page, chacune sur son onglet.

À gauche, d'où viennent les nombres :

- **RPG** ou **Mini RPG** : tous les joueurs de tmrpg.com, avec les nombres du site, lus une fois par jour. Un serveur montre le classement de son réglage `ranking`. Sans ce réglage, il montre ceux des autres serveurs ouverts par le même Warden.
- **Local** : les records du serveur.

À droite, l'ordre. Les colonnes restent les mêmes, sauf pour Cleared :

| Onglet | Ordre |
|---|---|
| Points | Points de tmrpg.com. N'existe pas en local |
| Average | Rang moyen sur les circuits finis. Il faut 30 circuits finis pour être classé sur tmrpg.com, 3 en local. Les autres sont à la fin, avec « - » |
| Top 3 | Premières places, puis deuxièmes, puis troisièmes |
| Tracks | Circuits finis |
| Cleared | Circuits validés, sur ceux des serveurs ouverts que tmrpg.com connaît, voir [Circuits validés](circuits.md#circuits-validés-051). N'existe pas en local *(0.51)* |

- Son propre rang est toujours en bas, au-delà des 100 premiers.
- Entre deux lectures du site, un nouveau record corrige le rang moyen, les podiums et le nombre de circuits, pas les points.
- Après le passage à la 0.47, les podiums de tmrpg.com arrivent avec la lecture suivante, un jour après au plus. D'ici là, l'onglet Top 3 dit dans combien de temps. *(0.48)*
- Si aucun classement du site n'a été lu, la partie RPG est comptée sur les circuits dont les records ont été lus. Le titre dit combien.

## Rang moyen

`/avg` *(0.2)* fait la moyenne de ses rangs sur les circuits finis. Il faut en avoir fini trois pour être classé. Un circuit non fini ne compte pas, à la différence de XAseco : le nombre de circuits est donc écrit à côté.

Avec le réglage `ranking` *(0.17)*, la partie RPG vient du classement de tmrpg.com, qui connaît tous les circuits : place, score, rang moyen et circuits finis. Sans lui, elle est comptée sur les circuits du serveur dont les records ont été lus.
