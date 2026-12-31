# Tableau de bord

Une page web privée, pour une seule personne, protégée par un mot de passe. Elle montre tous les serveurs de Warden : qui est là, sur quel circuit, la file, le journal et le chat.

C'est un programme à part, dans le dossier `dashboard/`. Il lit la base de Warden sans jamais y écrire. Il ne peut donc ni ralentir ni arrêter le jeu, et il marche même quand Warden est arrêté.

## Ce qu'il montre

| Partie | Contenu |
|---|---|
| Servers | État de chaque serveur, circuit en cours, dont le nom ouvre la page sur tmrpg.com quand il y est *(0.40)*, depuis combien de temps, temps qui reste *(0.26)*, joueurs, file |
| Logs | Journal, avec des filtres par serveur, sorte, joueur et mots |
| Chat | Chat public de chaque serveur, avec les messages non lus |
| Tracks | Circuits du serveur. Seulement si les actions sont activées |
| Players | Joueurs et sanctions, avec leurs points et leur rang sur tmrpg.com *(0.27)*. Seulement si les actions sont activées |

« Docs », en haut à droite, ouvre cette documentation. *(0.11)*

« Guide », à côté, ouvre le guide TMNF : comment se comportent le serveur de jeu, les ManiaLinks, les fichiers du jeu et les services externes, pour qui écrit un contrôleur. Il est en anglais, avec le même sommaire et la même recherche. *(0.35)* Son premier chapitre explique, pas à pas, comment créer un serveur. *(0.37)*

En haut du sommaire, « Caractères spéciaux » montre tous les caractères cochés dans `/chars`, rangés par catégorie. Un clic en copie un et l'ajoute à un texte à copier. La recherche d'une lettre ou d'un mot donne les caractères qui y ressemblent. La page suit les cases cochées dans le jeu.

Tout en haut, une bande jaune montre les [prix de la semaine](semaine.md) à payer à la main : à qui, combien et pourquoi. Elle part avec le bouton « Paid », si les actions sont activées, ou dans le jeu avec `/prizes`. *(0.42)*

Jamais de messages privés, de mots de passe ni d'adresses IP.

## Agir depuis la page

Facultatif *(0.3)*. Il faut `[dashboard]` dans `warden.toml` et `[warden]` dans `dashboard.toml`, avec le même fichier `socket`.

Sous chaque serveur en ligne, dans Servers :

| Bouton | Effet |
|---|---|
| Extend | Prolonge le circuit tout de suite, comme `/extend` *(0.26)* |
| Time left | Fixe le temps qui reste : `45`, `1h30` ou `90s` *(0.26)* |
| Skip, Restart | Passe ou recommence le circuit. La page demande avant : tout le monde perd sa course |
| Message | Ouvre le chat de ce serveur, pour y écrire |
| Add a track | Ouvre les circuits, pour en ajouter, en retirer ou en mettre en file |

Players permet d'avertir, renvoyer, rendre muet ou interdire un joueur, et de donner ou retirer un rang. « Relaunch Warden » est en bas de Servers.

## Ligne de commande

*(0.26)* Sous les boutons, un champ accepte une commande comme dans le jeu, avec ses raccourcis : `/extend`, `/juke 12`, `/ban login 24 raison`. La réponse de Warden s'affiche dessous.

- Une liste revient en texte, 40 lignes au plus : `/list rpg`, `/players`, `/bans`, `/ranks`.
- `/skip` passe le circuit sans vote.
- `/skip`, `/previous`, `/restart`, `/endround`, `/clearqueue` et `/mode … now` demandent d'abord s'il y a des joueurs. `/remove`, `/shuffle`, `/delrec` et `/add` demandent comme dans le jeu.
- Restent dans le jeu : les mots de passe, les messages privés, les votes et tout ce qui n'agit que sur l'écran d'un joueur, comme `/recs` ou `/w`. La page le dit.
- Un emoji est retiré, le jeu ne sait pas l'afficher.

Warden exécute la demande au nom d'un MasterAdmin, avec les mêmes droits et les mêmes messages que dans le jeu. `/logs` marque ces lignes `(dashboard)`.

## Protection

- Le programme n'écoute que sa propre machine. Un serveur web devant lui ajoute le HTTPS.
- Après trois mots de passe faux, l'attente double à chaque essai, jusqu'à 15 minutes.
- Changer le mot de passe ferme toutes les sessions.

L'installation est décrite dans `dashboard/README.md`.
