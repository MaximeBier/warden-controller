# Circuits et votes

## Quand le circuit change

Par défaut, un circuit n'a pas de fin. Il change par un vote, ou quand une personne qui en a le droit le demande.

Un serveur vide change de circuit tout seul après quatre heures. Warden redémarre alors le circuit un peu avant, après 3 h 50. *(0.6)* Il fait de même quand il n'y a que des spectateurs. *(0.24)* Tant que quelqu'un est en piste, même immobile, il ne fait rien. Si le jeu change quand même tout seul, Warden revient sur le circuit et l'écrit dans son journal.

`/playtime` dit depuis combien de temps le circuit en cours est joué. Une relance de Warden ne remet pas ce temps à zéro. *(0.27)*

## Limite de temps et prolongation

Un serveur peut fixer une durée par circuit, en Time Attack. *(0.10)*

- Le temps qui reste est affiché à droite, sous ManiaKarma. Jaune dans les cinq dernières minutes, rouge dans la dernière. *(0.13)* La commande `/map` le donne aussi.
- Warden prévient dix minutes et une minute avant la fin.
- `/extend` ajoute des minutes, à tout moment et autant de fois que l'on veut. *(0.11)*
- Un ami, un modérateur ou un administrateur prolonge tout de suite, sans vote. *(0.11)*
- Pour les autres, `/extend` lance un vote. Un spectateur peut le lancer aussi. *(0.11)*
- `/timeleft` fixe le temps qui reste sur ce circuit, même sur un serveur sans limite. *(0.13)*
- `/timelimit` change la durée sans toucher au fichier de réglages. *(0.11)*
- Le temps est compté par Warden et continue après une relance.

Voir `time_limit` et `extension` dans les [réglages](reglages.md).

## Votes

`/skip` et `/extend` lancent un vote de 60 secondes. `/y` ou `F5` pour oui, `/n` ou `F6` pour non.

- Il faut plus de la moitié des voix des joueurs en piste et actifs depuis moins de dix minutes. Si personne ne roule, tout le monde vote.
- Un spectateur ne peut ni lancer un vote ni voter quand quelqu'un roule. Seule exception : lancer `/extend`. *(0.11)*
- Seul sur le serveur, le vote passe tout de suite.
- Un seul vote à la fois, et une minute d'attente après un vote refusé.
- Un modérateur peut le faire passer (`/pass`) ou l'annuler (`/cancel`).

## La file

`/juke`, ou un clic sur un circuit dans `/list`. Tout le monde peut y mettre n'importe quel circuit du serveur, à tout moment. `/drop` retire le sien. Sans file, le circuit suivant est celui de la liste du serveur.

`/nextmap` donne le circuit qui vient ensuite, à celui qui le demande seulement. *(0.40)* Quand un changement est déjà lancé, par un vote ou par `/restart` par exemple, c'est le circuit de ce changement.

Un circuit ajouté avec `/add` entre dans la file de lui-même.

## La liste des circuits

`/list` ou `/l`. Chaque ligne donne le nom, l'auteur, les étoiles et son propre rang sur tmrpg.com. Les boutons « Filter », « Sort » et « Search » font la même chose que les mots écrits.

Sans mot, tous les circuits sont là.

| Mot | Garde |
|---|---|
| `nofin` | Les circuits qu'on n'a jamais finis |
| `finished` | Ceux qu'on a finis |
| `new` | Ceux qu'on n'a jamais joués |
| `notcleared` | Ceux qu'on n'a pas encore validés, avec le temps à battre, voir [plus bas](#circuits-validés-051) *(0.51)* |
| `stars:3` | Ceux de trois étoiles |
| `len:5-10` | Ceux dont le temps de l'auteur va de 5 à moins de 10 minutes |
| `karma:60` | Ceux d'au moins 60 de karma |
| `author:nom` | Ceux d'un auteur, par son login exact |
| un autre mot | Ceux dont le nom contient ce mot |

Les mots se combinent : `/list nofin stars:3 by:shortest`.

| Tri, après `by:` | Ordre |
|---|---|
| `number`, `name`, `author` | Numéro, nom ou auteur |
| `shortest`, `longest` | Temps de l'auteur |
| `easiest`, `hardest` | Étoiles |
| `karma` | Note |
| `recent`, `oldest` | Dernière fois où le circuit a été joué |
| `best`, `worst` | Son rang sur tmrpg.com *(0.4)* |
| `bestlocal`, `worstlocal` | Son rang local *(0.4)* |

`/list best` et `/list worst` sont des raccourcis. *(0.4)*

Les numéros suivent les étoiles, de la plus haute à la plus basse, et ne changent pas quand on trie. *(0.10)*

## Circuits validés *(0.51)*

Un objectif de longue haleine : valider tous les circuits. Un circuit est validé quand son temps sur tmrpg.com est assez proche du record du monde.

| Partie du site | Record / temps du joueur | Record de 10:00.00 | Record de 1:00.00 |
|---|---|---|---|
| RPG | 90 % au moins | 11:06.66 | 1:06.66 |
| Mini RPG | 97 % au moins | 10:18.55 | 1:01.85 |

C'est le « % of max » de tmrpg.com. Tous les temps du site comptent, où qu'ils aient été faits.

- `/cleared` donne le nombre du joueur et la règle. La page s'ouvre aussi depuis la fenêtre de bienvenue, la ligne « Clear », l'onglet « Cleared » et la liste « Not cleared ». Elle ne s'ouvre jamais toute seule *(0.52 ; en 0.51, une fois à l'arrivée)*.
- Le nombre d'un joueur porte sur les circuits de tous les serveurs ouverts, quel que soit le circuit en cours *(0.53)*. Un serveur avec [`ranking`](reglages.md#servers) compte sa partie du site. Un serveur sans `ranking` additionne RPG et Mini RPG, et `/cleared` donne le détail. Le nombre est devant le pseudo dans `/players`, sur la fiche du joueur (`/stats`), et dans le chat avec [`chat_prefix`](joueurs.md#messages).
- **Rien n'est acquis.** Quand le record du monde tombe, le temps à battre baisse aussi, et le circuit peut être à valider de nouveau.
- En course, la ligne « Clear » de Best times donne le temps à battre. Elle est verte quand le circuit est validé. Un clic ouvre `/cleared`.
- `/list notcleared`, ou le bouton « Not cleared » de `/list`, montre les circuits qui restent, les plus proches d'abord. Le titre compte ceux du serveur qui sont validés.
- L'onglet « Cleared » de `/leaderboard` classe les joueurs par nombre de circuits validés, voir [Statistiques](statistiques.md#classement-des-joueurs-047).
- Le décompte vient de tmrpg.com. Avec [`player_pages`](reglages.md#tmrpg) *(0.52)*, Warden lit la page d'un joueur quand il est là : tous ses temps y sont, et les records du monde. Son nombre est juste une minute ou deux après sa première arrivée.
- Les temps connus de Warden comptent tout de suite *(0.52)* : ceux faits ici, même si tmrpg.com ne les a pas, et ceux dont le site a le replay.
- Avec `top_pages` *(0.53)*, Warden lit aussi, peu à peu, les pages des premiers de chaque classement, pour remplir l'onglet « Cleared ». Entre deux lectures, leur nombre suit les records du monde connus.
- Pour les autres joueurs, les temps arrivent circuit par circuit, avec `refresh_ranks`, en trois semaines environ. D'ici là, le classement ne montre que les joueurs dont la page est lue, et son titre dit combien ils sont : « players loaded ». Sans `player_pages`, il montre tout le monde, et sur combien de circuits les temps sont lus.

« Not loaded » veut dire que les rangs de tmrpg.com ne sont pas encore lus pour ce circuit, ou que le temps du joueur n'y est pas encore connu. Voir `fill_ranks` dans les [réglages](reglages.md).

## La fiche du circuit

`/map` donne le temps de l'auteur, la date de sortie *(0.45)*, les récompenses TMX, la dernière fois où le circuit a été joué, le temps passé dessus par tous et par soi, son propre record, son rang RPG et l'écart avec le premier. Le temps restant s'y ajoute s'il y a une limite. *(0.10)* Deux liens ouvrent la page TMX et la page tmrpg.com.

La date de sortie est celle du premier envoi du circuit sur TMX. Une mise à jour par son auteur ne la change pas. La ligne manque quand le circuit n'est pas sur TMX, ou tant que TMX n'a pas répondu. *(0.45)*

## Ajouter et retirer

Réservé aux modérateurs.

- `/add <numéro TMX>` télécharge le circuit. S'il n'est pas sur tmrpg.com, Warden demande confirmation.
- `/remove` retire le circuit en cours, `/remove 12` le numéro 12. Warden demande confirmation, avec un avertissement en rouge si le circuit est sur tmrpg.com. Les temps restent dans la base : ils reviennent si le circuit revient.
- Le dernier circuit du serveur ne peut pas être retiré.

## Mélanger les circuits *(0.48)*

`/shuffle` met les circuits du serveur dans un ordre au hasard, une seule fois. Réservé aux modérateurs, dans le jeu ou depuis le tableau de bord. Warden demande confirmation : l'ordre d'avant est perdu.

- Le circuit en cours continue, et personne ne perd sa course. Le nouvel ordre commence au circuit suivant.
- Les circuits de la file passent toujours en premier.
- Les numéros de `/list` ne changent pas : ils suivent les étoiles, pas l'ordre de passage. `/nextmap` dit quel circuit vient ensuite.
- L'ordre est écrit dans le fichier `match_settings`, et reste après un redémarrage.
- Pendant un changement de circuit, la commande est refusée : il faut réessayer quand la course a repris.
