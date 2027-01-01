# Administration

Les commandes sont dans la page [Commandes](commandes.md#administrer-les-circuits). Cette page explique comment elles marchent.

## Rangs

Chaque rang a les droits des rangs en dessous.

| Rang | Peut en plus |
|---|---|
| Player | Toutes les commandes de joueur |
| Friend | Entrer à tout moment sur un serveur de membres, passer un circuit sans vote |
| Moderator | Gérer la file et les votes, ajouter et retirer des circuits, avertir, renvoyer, rendre muet, interdire |
| MasterAdmin | Donner et retirer les rangs, supprimer un record, régler le serveur, relancer Warden, lire le journal |

- Les MasterAdmins sont écrits dans `warden.toml`. Les autres rangs se donnent dans le jeu, avec `/friend` et `/mod`.
- Rangs, interdictions et joueurs muets valent sur tous les serveurs de Warden.
- Personne ne peut agir sur un rang égal ou plus haut, ni défaire ce qu'un rang plus haut a décidé.

## Comptes d'un même joueur *(0.50)*

Un joueur qui vient avec un autre compte n'y retrouve rien : pour Warden, un compte est un joueur. `/link <login> <login principal>` relie les deux. Le compte principal n'a pas besoin d'être déjà venu, s'il est dans le classement de tmrpg.com.

| Sur les deux comptes | Reste à chaque compte |
|---|---|
| Meilleur temps, à l'écran, dans `/map`, `/list` et `/c` | Rang, interdiction, droit de parole |
| Points et place au classement de tmrpg.com | Réglages, panneaux, votes |
| `/stats`, `/avg`, `/active`, visites, temps de jeu, dons | Choix de cacher ses temps de secteur |

- Une seule ligne par joueur dans les records locaux et au circuit de la semaine : son meilleur temps, sous le compte qui l'a roulé.
- Les listes de tmrpg.com et de Dedimania ne changent pas. Un temps leur est toujours envoyé sous le compte qui l'a roulé.
- Rien n'est déplacé ni effacé : `/unlink <login>`, ou le bouton de `/accounts`, rend à chacun ce qu'il avait.
- Le lien vaut sur tous les serveurs de Warden.

Un replay mis sur TMX compte parfois, sur tmrpg.com, pour un autre compte que celui qui l'a roulé. La même course y est alors deux fois, l'une sous l'autre, avec le même temps. La liste montrée dans le jeu reste celle du site, avec les deux lignes.

L'onglet « To check » de `/accounts` *(0.51)* donne les comptes dans ce cas : même temps côte à côte sur trois circuits au moins. Là où Warden ne connaît que les rangs, pas encore les temps, il en faut cinq, et presque tous leurs circuits communs. C'est un indice, pas une preuve : rien n'est relié sans le bouton « Link ». Aucune demande de plus n'est faite au site.

## Renvois et interdictions

`/ban <login>` demande une durée : 1 heure, 3 heures, 1 jour, 1 semaine, 30 jours ou pour toujours. En écrivant la commande, toute durée jusqu'à un an est acceptée.

Une liste noire partagée peut être importée, voir [Installation](installation.md#commandes-du-programme). `/unban` fait une exception pour un joueur de cette liste.

## Boutons sous le chat

Les personnes avec un rang ont une rangée de boutons sous le chat, dix au plus. Au départ : circuit précédent, rejouer, suivant, accepter le vote, annuler le vote, joueurs.

`/buttons` les change : icône, commande, ordre, et rang qui voit chaque bouton. « Allow » donne à un Friend un bouton de Moderator, pour rejouer, gérer la file, les votes ou les circuits, et rien d'autre.

## Nom du serveur

`/name` change le nom dans le jeu. Avec le réglage `names`, plusieurs noms passent à tour de rôle. *(0.25)*

- `/comment` change la description. Avec le réglage `comment`, celle du fichier revient au prochain changement d'un nom qu'elle cite, ou à la relance. *(0.42)*
- `/names 20` donne à chacun vingt minutes, sur tous les serveurs à la fois. `/names off` arrête le changement, `/names` seul dit où l'on en est. *(0.26)*
- Rien ne l'annonce dans le chat. *(0.27)*
- Hors du jeu, le nom reste le même : c'est `plain_name`, sur Discord, le tableau de bord et dans les statistiques. *(0.25)*

## Modes de jeu

`/mode` *(0.2)* propose Time Attack, Rounds et Cup.

| Réglage | Mode |
|---|---|
| Points pour gagner. On peut écrire un nombre jusqu'à 10 000 *(0.10)* | Rounds, Cup |
| Points de chaque manche : trois listes prêtes, ou la sienne *(0.10)* | Rounds, Cup |
| Manches par circuit | Cup |
| Nombre de gagnants | Cup |
| Manches d'échauffement | Rounds, Cup |
| Temps pour finir après le premier | Rounds, Cup |

Le mode démarre avec le circuit suivant, ou tout de suite en redémarrant celui en cours. `/endround` termine la manche. Rien n'est envoyé à tmrpg.com ni à Dedimania hors du Time Attack.

## Journal

`/logs` montre les commandes, votes, arrivées, changements de circuit et problèmes des 30 derniers jours. On filtre par sorte, par joueur, par mots, ou seulement les échecs. `/logs kick` cherche un mot. Les messages privés et les mots de passe n'y sont jamais.

## Caractères et images

`/chars` montre des groupes de caractères spéciaux. On clique ceux que le jeu affiche bien. *(0.2)*

- Les familles courantes y sont en entier, avec des pages. *(0.10)*
- « New » montre quelques exemples des familles rares, sur une page : cocher un exemple ajoute sa famille au menu.
- Les codes au-delà de U+FFFF, comme les emojis, n'y sont pas : le jeu les refuse. *(0.26)*
- « Film » fait défiler les caractères dont on ne sait rien, une page par seconde, pour les lire dans une vidéo de l'écran. `/chars film 20` part de la page 20. *(0.24)*
- En vert, ce qui est coché ; en jaune, ce qui est déduit du fichier `characters.json`, à côté de la base ; en orange, ce qui n'est pas sûr. Un clic corrige. « Page OK » valide la page et passe à la suivante, « Everything OK » valide le reste du groupe. Rien de déduit n'est enregistré avant. *(0.25)*

`/image http://...` dit si son propre jeu charge une image. *(0.3)* Elle sert avant d'activer un thème à images. Le jeu refuse les adresses en `https`.

## Relancer Warden

`/w relaunch`. Le jeu continue, les courses en cours aussi. Les panneaux reviennent après quelques secondes.
