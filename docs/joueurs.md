# Joueurs et chat

## Arrivée

Un message annonce chaque arrivée avec le rang, la région et la place au classement du jeu. Un autre annonce les départs avec la durée de la visite. Une nouvelle personne est annoncée comme « New Player ».

Une fenêtre de bienvenue présente les commandes utiles. *(0.5)* Elle revient à chaque arrivée tant que le joueur n'a utilisé aucune commande de Warden, écrite ou d'un clic. *(0.12)* `/welcome` la rouvre. *(0.10)* Elle dit combien de circuits le joueur a validés, et mène à l'explication. *(0.51)* Elle donne aussi le lien du Discord *(0.26)* et celui qui ajoute le serveur aux favoris *(0.29)*, quand ils sont réglés.

Un joueur immobile reste en piste : Warden ne l'envoie plus parmi les spectateurs. *(0.24)*

## Temps de jeu

Le temps en piste compte toujours, sauf quand le joueur est sûrement absent *(0.24)* :

- il n'a passé aucun checkpoint dans sa course,
- et il n'a donné aucun signe de vie depuis quinze minutes : ni restart, ni arrivée, ni message, ni commande, ni bouton de Warden.

Ces quinze minutes comptent, puis le temps s'arrête jusqu'au prochain signe de vie. Après un checkpoint, tout compte jusqu'à la fin de la course, même une heure sans bouger. Être placé au départ par le jeu, par exemple sur un nouveau circuit, n'est pas un signe de vie. Le temps des spectateurs est compté à part. Le temps enregistré avant la 0.24 ne change pas.

## Serveur de membres

Avec `access = "members"`, un inconnu ne joue que si une personne avec un rang est sur ce serveur. Une fois en jeu, il le reste, même si le dernier membre part.

Sinon, il attend en spectateur, sans limite de temps et sans pouvoir passer joueur *(0.21)* :

- Une fenêtre donne la raison, avec un bouton par serveur de `join_servers` pour y aller.
- Le serveur du jeu le garde en spectateur. Si un moyen passe quand même, Warden l'y remet, à chaque fois. Il n'est jamais expulsé. *(0.22)*
- Il ne compte pas comme présent : ni annonce, ni vote, ni commande, ni statistique. Le circuit peut être relancé avant les quatre heures comme si le serveur était vide.
- Dès qu'un membre arrive, il peut jouer. Il est alors annoncé comme tout le monde.
- Il attend encore après une relance de Warden.

Avant la 0.21, il était expulsé.

## Messages

- `/pm <login> <message>` envoie un message privé, `/r <message>` répond au dernier. Ils ne sont écrits dans aucun journal.
- `/afk` prévient tout le monde qu'on s'absente et passe en spectateur. On revient jouer quand on veut. *(0.11)*
- `/chatlog` montre les derniers messages publics.
- Avec `chat_prefix`, le nombre de [circuits validés](circuits.md#circuits-validés-051) du joueur précède son pseudo, entre crochets et en blanc : `[100] [Pseudo] message` *(0.53 ; en vert et sans crochets avant)*. Rien devant celui qui n'en a aucun. Il remplace les signes du rang et du gagnant de la semaine. *(0.51)*
- Le jeu ne sait pas ajouter ce nombre : avec `chat_prefix`, tout le chat passe par Warden. Le serveur de jeu le reprend quand Warden s'arrête, même brutalement, si le service a la ligne `ExecStopPost` de `deploy/warden.service`.

## Karma

Chaque joueur donne une note au circuit, de `---` à `+++`, dans le chat ou avec les boutons du panneau. Il peut la changer. La note du circuit est la moyenne, de 0 à 100.

- `/karma` donne la note, `/karma details` dit qui a voté quoi, avec les pseudos. *(0.9)* Un clic sur le panneau, ailleurs que sur les boutons de vote, ouvre la même fenêtre. *(0.9)* Tous les joueurs y ont accès.
- Un serveur peut exiger d'avoir fini le circuit avant de voter, avec `vote_needs_finish`.
- Avec [ManiaKarma](services.md#maniakarma), la note est partagée avec d'autres serveurs. Des votes faits ailleurs, seuls les totaux et ceux des joueurs présents sont connus : quand il en manque dans la liste, elle donne le total de tous les serveurs. *(0.36)*

## Dons

Avec `donations = true`, `/donate 100` donne 100 coppers au compte du serveur. *(0.5)* Le jeu demande confirmation au joueur. Le minimum est de 10. Le jeu garde une taxe : sur 20 coppers donnés, le serveur en reçoit 18. `/topdons` compte ce que le joueur a donné. À partir de 100, un merci public est envoyé. `/topdons` montre les 100 plus grands donateurs, tous serveurs réunis.

- Il faut un compte United : un compte Nations n'a pas de coppers. *(0.36)*
- Un don compte seulement quand le jeu dit qu'il est payé, et une seule fois, même si Warden est relancé entre-temps. *(0.36)* Si le serveur de jeu lui-même redémarre avant la réponse, Warden ne peut plus savoir : le don n'est pas compté, et le journal le dit.
- Sans réponse du joueur, il peut demander un autre don après cinq minutes. *(0.36)* La première question compte encore pendant un jour.
