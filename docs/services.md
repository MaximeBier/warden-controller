# Services externes

Warden marche sans aucun service. Une panne d'un site ne bloque jamais le jeu : Warden réessaie plus tard.

| Service | Reçu | Envoyé | Au départ |
|---|---|---|---|
| tmrpg.com | Records, étoiles | Replays des records personnels, si `send` est actif | Lecture seule |
| Dedimania | Records avec leurs temps intermédiaires | Temps, si `send` est actif | Éteint |
| TMX | Circuits, récompenses, replays | Rien | Actif |
| ManiaKarma | Note partagée | Votes des joueurs | Éteint |
| Discord | Messages et commandes du propriétaire | Ce qui se passe en jeu | Éteint |

## tmrpg.com

- Les records sont lus à chaque circuit. Les étoiles aussi.
- Avec `fill_ranks`, les rangs de tous les circuits sont lus à l'avance, un circuit par minute et par serveur, une seule fois pour tous. *(0.8)* Sans lui, ils sont connus une fois le circuit joué ici.
- Avec `replays = true` *(0.17)*, se comparer à un record lit son replay sur `replays.tmrpg.com`, une seule fois. Rien n'est téléchargé d'avance.
- Avec `find_replays` *(0.20)*, Warden vérifie si le replay d'un record affiché existe, sans le télécharger. La réponse est gardée ; un replay absent est cherché à nouveau après 30 jours. Au premier refus, il s'arrête un jour.
- Avec `ranking` *(0.17)*, le classement RPG ou Mini RPG est lu une fois par jour. Après un échec, l'ancien reste jusqu'au lendemain.
- Ces deux lectures demandent l'accord du propriétaire du site.
- Pour envoyer les replays, Warden doit tourner sur la machine du serveur de jeu et pouvoir lire son dossier `Tracks`. Seul un meilleur temps est envoyé.

## Dedimania

- Il faut un compte de serveur pour lire les records.
- `send` doit rester éteint tant que Dedimania n'a pas accepté Warden, qui est un nouveau contrôleur.
- Les courses de moins de 6 secondes, les circuits de moins de 8 secondes et les comptes sans connexion Internet ne sont pas envoyés.

## TMX

TMX (`tmnf.exchange`) donne les circuits de `/add`, les récompenses, le meilleur temps publié, et les replays où Warden lit les temps intermédiaires qui manquent. `tmx_replays = false` arrête cette lecture.

## ManiaKarma

Avec `[servers.karma]`, la note vient de tous les serveurs inscrits. Le serveur s'y inscrit au premier appel. Son nom, les circuits et le login de chaque votant sont envoyés.
