# Réglages

Copier `warden.example.toml` en `warden.toml`, puis l'adapter. Ce fichier contient des mots de passe : il reste privé.

- `warden check` vérifie le fichier avant de relancer.
- Un nom inconnu empêche le démarrage. C'est voulu : une faute de frappe se voit tout de suite.
- Un réglage arrivé avec une version empêche les versions d'avant de démarrer. Le retirer avant de revenir en arrière.
- `tell_names`, de la 0.26, n'a plus d'effet. Il peut être retiré. *(0.27)*
- `favourite_link`, de la 0.29, n'a plus d'effet. Il peut être retiré. *(0.37)*
- Le fichier est lu au démarrage. Seul `level` peut changer sans relance.

## En tête du fichier

| Réglage | Valeur de départ | Effet | Depuis |
|---|---|---|---|
| `database` | | Fichier de la base | 0.1 |
| `backups` | aucune copie | Dossier des copies quotidiennes | 0.1 |
| `backups_kept` | `14` | Nombre de copies gardées | 0.1 |
| `master_admins` | | Logins avec tous les droits | 0.1 |
| `tmx_replays` | `true` | Cherche sur TMX les temps intermédiaires qui manquent, et la route des records *(0.39)* | 0.1 |
| `activity_days` | `30` | Durée de `/logs`, en jours. `0` ne garde rien | 0.1 |
| `chat_days` | `30` | Durée du chat gardé pour le tableau de bord. `0` ne garde rien | 0.1 |
| `logo` | absent | Adresse publique, en `http`, d'une image carrée pour le bouton Warden, et pour l'en-tête de `/w` et `/welcome` *(0.32)* | 0.16 |
| `theme_pictures` | absent | Adresse publique des images du thème parchment, en `http` | 0.4 |

## `[dashboard]`

| Réglage | Effet | Depuis |
|---|---|---|
| `socket` | Fichier par lequel le [tableau de bord](tableau-de-bord.md) demande une action. Absent : il ne fait que montrer | 0.3 |

## `[discord]`

| Réglage | Effet | Depuis |
|---|---|---|
| `token_file` | Fichier qui contient le jeton du bot | 0.6 |
| `invite` | Adresse d'invitation, donnée par `/discord`, `/w`, `/welcome` et le bouton Discord en haut à gauche | 0.26 |
| `icon` | Adresse publique, en `http`, d'une image carrée pour ce bouton. Absent : une icône du jeu | 0.29 |
| `guild` | Numéro du serveur Discord. Utile seulement si une autre personne l'a créé | 0.6 |
| `owner` | Numéro du propriétaire. Utile seulement si une autre personne a créé le bot | 0.6 |
| `roles` | `true` : chacun [choisit les serveurs qu'il voit](discord.md#choisir-ses-serveurs) | 0.15 |
| `silent` | `true` : arrivées, records et chat sans notification. `logs` n'est pas concerné | 0.15 |
| `members_write` | `true` : tous ceux qui voient le chat d'un serveur sur Discord [écrivent dans le jeu](discord.md#écrire-dans-le-jeu), pas seulement le propriétaire | 0.47 |
| `track_of_the_week` | `true` : un salon et un rôle pour [être mentionné](discord.md#être-mentionné-pour-le-circuit-de-la-semaine) à chaque circuit de la semaine. Demande `roles` | 0.50 |
| `announce_week` | `false` : Warden n'[annonce](discord.md#être-mentionné-pour-le-circuit-de-la-semaine) plus le nouveau circuit dans ce salon | 0.54 |

## `[log]`

| Réglage | Valeur de départ | Effet | Depuis |
|---|---|---|---|
| `level` | `debug` | Détail : `info`, `debug` ou `trace` | 0.1 |
| `folder` | à côté de la base | Dossier du journal | 0.1 |
| `max_mb` | `10` | Taille d'un fichier | 0.1 |
| `files` | `10` | Nombre de fichiers | 0.1 |

## `[sections]`

Comment `/secrecs` reconnaît les routes, et quand cacher un temps trop rapide ou prévenir son auteur.

`automatic`, `hide`, `runs` et `agree` ne concernent que les temps dont Warden ne connaît pas les checkpoints.

| Réglage | Valeur de départ | Effet | Depuis |
|---|---|---|---|
| `automatic` | `true` | Cache sans attendre un modérateur | 0.1 |
| `hide` | `85` | Cache un temps sous ce pourcentage du meilleur temps reconnu | 0.1 |
| `runs` | `5` | Nombre de joueurs qui doivent être d'accord | 0.1 |
| `agree` | `5` | Écart entre eux, en pourcentage | 0.1 |
| `routes` | `true` | Demande au serveur de jeu où étaient les voitures, pour savoir quels checkpoints sont derrière chaque temps. `false` : `/secrecs` n'a qu'une liste, par numéro de section | 0.29 |
| `pause` | `300` | Arrêt permis au serveur de jeu pour cela, en millisecondes. Au-delà, Warden attend la fin du circuit, sauf pour une course finie : il la demande seule, ce qui est bien plus court *(0.48)*. `150` jusqu'à la 0.38 | 0.29 |
| `pause_at_finish` | `500` | Le même arrêt quand quelqu'un vient de finir : son parcours donne toute la route | 0.39 |
| `pause_at_end` | `10000` | Le même arrêt à la fin du circuit, quand plus personne ne roule. Au-delà, Warden ne demande rien. `1000` jusqu'à la 0.38 | 0.31 |
| `warn` | `85` | Prévient un joueur dont le temps de section est sous ce pourcentage du meilleur temps connu. `0` : jamais, et pas de message non plus quand il quitte la route du record | 0.32 |
| `warn_first` | `97` | Le même seuil, sur un circuit que le joueur n'a jamais fini | 0.32 |

## `[tmrpg]`

| Réglage | Valeur de départ | Effet | Depuis |
|---|---|---|---|
| `read` | `true` | Lit les records | 0.1 |
| `send` | `false` | Envoie les replays | 0.1 |
| `fill_ranks` | `false` | Lit à l'avance les rangs de tous les circuits | 0.7, à utiliser depuis la 0.8 |
| `refresh_ranks` | `0` | Tient les rangs à jour : lit chaque jour les records récents du site, relit les circuits qui ont bougé, puis ce nombre d'autres circuits par jour, les plus anciens d'abord. `0` : rien. Demander l'accord du site | 0.32 |
| `player_pages` | `false` | Lit la page de chaque joueur présent, avec tous ses temps, une fois par jour au plus et 100 pages par jour en tout. Sert aux [circuits validés](circuits.md#circuits-validés-051). Demander l'accord du site | 0.52 |
| `top_pages` | `0` | Avec `player_pages`, lit aussi les pages de ce nombre de premiers de chaque classement, une par minute et 80 par jour au plus, chacune une fois par semaine. Remplit l'onglet « Cleared » de `/leaderboard`. Demander l'accord du site | 0.53 |
| `replays` | `false` | Lit les checkpoints d'un record dans son replay quand un joueur s'y compare. Demander l'accord du site | 0.17 |
| `fill_replays` | `false` | Avec `replays`, lit aussi peu à peu les replays des autres records du circuit joué, un toutes les cinq minutes et 30 par jour au plus. Demander l'accord du site | 0.39 |
| `replays_url` | `https://replays.tmrpg.com` | Adresse des replays | 0.17 |

## `[[servers]]`

Un bloc par serveur de jeu.

| Réglage | Valeur de départ | Effet | Depuis |
|---|---|---|---|
| `key` | | Nom court du serveur dans la base | 0.1 |
| `old_key` | absent | Ancien nom court. Warden renomme le serveur et garde tout | 0.10 |
| `address` | `127.0.0.1:5000` | Adresse XML-RPC du serveur de jeu. Jamais ouverte sur Internet | 0.1 |
| `user` | `SuperAdmin` | Compte XML-RPC | 0.1 |
| `password` | | Son mot de passe. `env:NOM` le lit dans une variable | 0.1 |
| `access` | `open` | `open`, ou `members` pour un [serveur de membres](joueurs.md#serveur-de-membres) | 0.1 |
| `join_servers` | vide | Serveurs où jouer en attendant un membre, avec un bouton pour chacun : `[{ name = "Nom", login = "login" }]` *(0.21)* | 0.21 |
| `other_servers` | vide | La même chose en texte, sans bouton, si `join_servers` est vide | 0.1 |
| `names` | vide | Noms du serveur dans le jeu, à tour de rôle, dans l'ordre et en boucle. Des listes de même longueur changent ensemble sur tous les serveurs. Vide : le nom ne change pas | 0.25 |
| `name_minutes` | `20` | Durée de chacun de ces noms, en minutes. Un choix fait avec `/names` passe avant, sur tous les serveurs *(0.26)* | 0.25 |
| `comment` | vide | Description du serveur dans la liste du jeu. Le `key` d'un serveur ouvert entre accolades, comme `{mini}`, y devient son nom du moment, avec ses couleurs. Un lien s'écrit `$l[adresse]texte$l`, et `"""` permet plusieurs lignes. Un lien `tmtp://` vers un serveur ou ses favoris n'y marche pas. Vide : Warden n'y touche pas | 0.42 |
| `join_message` | vide | Message envoyé dans le chat à chaque joueur qui arrive, et à lui seul. Un lien s'écrit `$l[adresse]texte$l` | 0.11 |
| `hold_map` | `true` | Reste sur le circuit malgré la limite de quatre heures du jeu | 0.1 |
| `time_limit` | `0` | Durée d'un circuit en minutes. `0` : pas de fin. Un choix fait en jeu avec `/timelimit` passe avant *(0.11)* | 0.10 |
| `extension` | `30` | Minutes ajoutées par `/extend`. Même règle | 0.10 |
| `vote_needs_finish` | `false` | Il faut avoir fini le circuit pour le noter | 0.1 |
| `match_settings` | `MatchSettings/warden.txt` | Liste des circuits, dans le dossier `Tracks` | 0.1 |
| `weekly_track` | `true` | [Circuit de la semaine](semaine.md) | 0.3 |
| `weekly_prizes` | absent | Coppers des premiers : `coppers`, la liste des prix, et `weekly_limit`, le maximum d'une semaine, sauf accord donné avec `/weekprizes` *(0.57)*. Absent : aucun paiement. Voir [Prix en coppers](semaine.md#prix-en-coppers) | 0.3 |
| `settings_from` | absent | Partage les boutons, les modes et les caractères d'un autre serveur, donné par sa `key` | 0.9 |
| `donations` | `false` | Accepte `/donate` et `/topdons`. Le serveur de jeu doit avoir un compte United avec quelques coppers, car le jeu peut refuser la demande s'il n'en a pas. Pour les premiers, un joueur les envoie au login du serveur par la messagerie du jeu | 0.5 |
| `chat_prefix` | `false` | Nombre de [circuits validés](circuits.md#circuits-validés-051) devant les pseudos du chat *(0.51, le signe du rang avant)*. Tout le chat passe alors par Warden : le service doit avoir la ligne `ExecStopPost` de `deploy/warden.service` | 0.4 |
| `discord` | selon `access` | Ce que tout le monde lit sur [Discord](discord.md#qui-voit-quoi) | 0.6 |
| `plain_name` | nom du serveur | Nom hors du jeu : Discord, tableau de bord et statistiques. Il s'appelait `discord_name`, qui marche encore | 0.10 |
| `ranking` | aucun | `rpg` ou `mini` : classement de tmrpg.com pour `/avg`, `/leaderboard` et l'arrivée, lu une fois par jour. Demander l'accord du site | 0.17 |
| `tmrpg_send` | comme `[tmrpg]` | Autre choix que `send` pour ce serveur | 0.1 |

## `[servers.dedimania]`

| Réglage | Valeur de départ | Effet | Depuis |
|---|---|---|---|
| `login` | | Compte du serveur | 0.1 |
| `password` | | Son mot de passe. Dedimania le reçoit sans chiffrement | 0.1 |
| `nation` | | Pays, en trois lettres | 0.1 |
| `send` | `false` | Envoie les temps. Attendre l'accord de Dedimania | 0.1 |
| `send_during_map` | `true` | Avec `send`, envoie un nouveau premier dès qu'il est roulé. Sinon, tout part à la fin du circuit | 0.45 |
| `tell_players` | selon `access` | Avec `send`, annonce qui arrive et qui part, pour le dernier serveur joué. Sans ce réglage : oui sur un serveur ouvert, non sur un serveur de membres | 0.45 |

## `[servers.karma]`

| Réglage | Effet | Depuis |
|---|---|---|
| `url` | Adresse du service ManiaKarma | 0.1 |
| `nation` | Pays, en trois lettres | 0.1 |

## Du côté du jeu

Ces réglages ne sont pas dans `warden.toml` : ils appartiennent au serveur de jeu.

- `chat_time`, dans la liste des circuits (`match_settings`), est la durée de l'écran de fin, en millisecondes. Le jeu y ajoute 9 secondes : avec `10000`, l'écran reste 19 secondes, avec `3000`, 12 secondes. Mesuré le 30 décembre 2026. Avec `0`, il n'ajoute rien et l'écran de fin disparaît.
- `VehicleNetQuality` : le garder à 0, voir [Installation](installation.md#installer).
