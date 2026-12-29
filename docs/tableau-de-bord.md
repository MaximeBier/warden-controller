# Tableau de bord

Une page web privée, pour une seule personne, protégée par un mot de passe. Elle montre tous les serveurs de Warden : qui est là, sur quel circuit, la file, le journal et le chat.

C'est un programme à part, dans le dossier `dashboard/`. Il lit la base de Warden sans jamais y écrire. Il ne peut donc ni ralentir ni arrêter le jeu, et il marche même quand Warden est arrêté.

## Ce qu'il montre

| Partie | Contenu |
|---|---|
| Servers | État de chaque serveur, circuit en cours, joueurs, file |
| Logs | Journal, avec des filtres par serveur, sorte, joueur et mots |
| Chat | Chat public de chaque serveur, avec les messages non lus |
| Tracks | Circuits du serveur. Seulement si les actions sont activées |
| Players | Joueurs et sanctions. Seulement si les actions sont activées |

« Docs », en haut à droite, ouvre cette documentation. *(0.11)*

En haut de son sommaire, « Caractères spéciaux » montre tous les caractères cochés dans `/chars`, rangés par catégorie. Un clic en copie un et l'ajoute à un texte à copier. La recherche d'une lettre ou d'un mot donne les caractères qui y ressemblent. La page suit les cases cochées dans le jeu.

Jamais de messages privés, de mots de passe ni d'adresses IP.

## Agir depuis la page

Facultatif *(0.3)*. Il faut `[dashboard]` dans `warden.toml` et `[warden]` dans `dashboard.toml`, avec le même fichier `socket`.

On peut alors écrire dans le chat, ajouter, retirer ou mettre en file un circuit, passer le circuit, avertir, renvoyer, rendre muet ou interdire un joueur, donner ou retirer un rang, et relancer Warden.

Warden exécute la demande au nom d'un MasterAdmin, avec les mêmes droits et les mêmes messages que dans le jeu. `/logs` marque ces lignes `(dashboard)`. Supprimer un record, changer un mot de passe ou envoyer un message privé n'est pas possible depuis la page.

## Protection

- Le programme n'écoute que sa propre machine. Un serveur web devant lui ajoute le HTTPS.
- Après trois mots de passe faux, l'attente double à chaque essai, jusqu'à 15 minutes.
- Changer le mot de passe ferme toutes les sessions.

L'installation est décrite dans `dashboard/README.md`.
