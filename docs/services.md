# Services externes

Warden marche sans aucun service. Une panne d'un site ne bloque jamais le jeu : Warden réessaie plus tard.

| Service | Reçu | Envoyé | Au départ |
|---|---|---|---|
| tmrpg.com | Records, étoiles | Replays des records personnels, si `send` est actif | Lecture seule |
| Dedimania | Records avec leurs temps intermédiaires | Temps, si `send` est actif | Éteint |
| TMX | Circuits, récompenses, replays | Rien | Actif |
| ManiaKarma | Note partagée | Votes des joueurs | Éteint |
| Discord | Messages du chat, commandes du propriétaire | Ce qui se passe en jeu | Éteint |

## tmrpg.com

- Les records sont lus à chaque circuit. Les étoiles aussi.
- Le site met du temps à montrer un nouveau record. Warden ajoute à sa liste les temps faits ici qui attendent d'être envoyés, ou envoyés depuis moins de sept jours, même après une relance. *(0.44)* Un temps que le site refuse n'y est pas.
- Avec `fill_ranks`, les rangs de tous les circuits sont lus à l'avance, un circuit par minute et par serveur, une seule fois pour tous. *(0.8)* Sans lui, ils sont connus une fois le circuit joué ici.
- Avec `replays = true` *(0.17)*, se comparer à un record lit son replay sur `replays.tmrpg.com`, une seule fois, même si le site ne l'a pas *(0.39)*. Rien n'est téléchargé d'avance, sauf avec `fill_replays`.
- Avec `ranking` *(0.17)*, le classement RPG ou Mini RPG est lu une fois par jour. Après un échec, l'ancien reste jusqu'au lendemain.
- Avec `refresh_ranks` *(0.32)*, les rangs restent à jour sans attendre que le circuit soit joué ici :
  - une fois par jour et par classement, Warden lit les records récents du site. Seules les places 1 à 10 y figurent ;
  - il relit les circuits de cette liste, un par minute ;
  - il relit aussi les circuits lus il y a le plus longtemps, répartis sur la journée. Ceux à 1 étoile n'en font pas partie : seules leurs dix premières places donnent des points.
- Avec `player_pages` *(0.52)*, Warden lit la page d'un joueur présent, dans la partie du site de ce serveur. Sans `ranking`, ce sont les parties des autres serveurs, donc deux pages en général *(0.53)* :
  - une fois par jour au plus pour chacun, 100 pages par jour en tout, et 20 secondes entre deux ;
  - seulement si le site connaît son login. Chaque compte d'un même joueur est lu ;
  - la page donne ses temps et ses rangs, et le record du monde de chaque circuit.
- Avec `top_pages` en plus *(0.53)*, Warden lit les pages des premiers de chaque classement quand aucun joueur présent n'attend la sienne : une par minute et 80 par jour au plus, chacune une fois par semaine. Il s'arrête aussi après un refus.
- Ces lectures demandent l'accord du propriétaire du site.
- Quand le site refuse une demande (403 ou 429), Warden arrête toutes ses lectures en arrière-plan pendant un jour, ou plus longtemps si le site le demande. Une relance n'y change rien. *(0.33)*
  - Ce qu'un joueur attend est encore demandé : les records du circuit joué, et le replay d'un record auquel il se compare.
  - Les replays à envoyer attendent aussi ce délai.
- Pour envoyer les replays, Warden doit tourner sur la machine du serveur de jeu et pouvoir lire son dossier `Tracks`. Seul un meilleur temps est envoyé. Quand il manque au replay les temps des checkpoints, Warden le redemande une fois au serveur de jeu, une seconde plus tard. Quand le serveur de jeu refuse le replay, Warden le redemande après une seconde, puis trois secondes plus tard. *(0.55)*

## Dedimania

- Il faut un compte de serveur pour lire les records.
- Les temps partent à la fin du circuit, et aussi quand il recommence, par `/restart` ou `/replay` *(0.45 ; avant, ils attendaient un autre circuit)*. D'ici là, Warden les montre déjà dans la liste, même après une relance, et un temps moins bon ne remplace jamais celui qui attend. *(0.44)*
- Un nouveau premier de Dedimania part dès qu'il est roulé, sans attendre la fin du circuit. *(0.45)* Il y en a un au plus toutes les 5 minutes : si le record est battu plusieurs fois, seul le meilleur part. Quand Dedimania ne le prend pas, il est gardé et repart à la fin du circuit. `send_during_map = false` arrête cet envoi.
- Avec `send`, Warden annonce l'arrivée et le départ de chaque joueur : son login, son pseudo, son pays et son classement. C'est ce qui remplit le dernier serveur joué, que tout le monde peut voir sur Dedimania et MetaStats. *(0.45)* Un serveur de membres n'annonce personne, sauf avec `tell_players = true`. Les joueurs qui attendent un membre ne sont jamais annoncés.
- `send` doit rester éteint tant que Dedimania n'a pas accepté Warden, qui est un nouveau contrôleur.
- Les courses de moins de 6 secondes, les circuits de moins de 8 secondes et les comptes sans connexion Internet ne sont pas envoyés.

## TMX

TMX (`tmnf.exchange`) donne les circuits de `/add`, les récompenses, le meilleur temps publié, et les replays où Warden lit les temps intermédiaires qui manquent et, une fois par circuit, la route du record *(0.35)*. `tmx_replays = false` arrête cette lecture.

Le numéro TMX d'un circuit est lu dans le nom de son fichier quand il y est. *(0.32)*

Quand TMX refuse une demande (403 ou 429), Warden ne lui demande plus que ce qu'un joueur attend pendant un jour, ou plus longtemps si le site le demande. *(0.39)*

## Replays lus au fil du temps

Un replay dit où le joueur est passé, donc la route de son record pour `/cptms`, et ses temps intermédiaires. Warden lit ceux du circuit en cours peu à peu, tant que quelqu'un est sur le serveur. *(0.39)*

- Sur TMX, avec `tmx_replays`. Sur tmrpg.com, seulement avec `replays` et `fill_replays` : il faut l'accord du site.
- Un replay toutes les cinq minutes au plus sur chaque site, pour tous les serveurs ensemble, et au plus 100 par jour sur TMX et 30 sur tmrpg.com. Ceux que les comparaisons des joueurs demandent à tmrpg.com comptent dans les 30, mais ne sont jamais refusés.
- D'abord les records des joueurs présents sur le serveur, puis les autres, du meilleur au moins bon. Ceux qui sont sur TMX sont lus là, jamais sur tmrpg.com.
- Seuls les replays des records affichés sont lus, ceux auxquels un joueur peut se comparer. Warden passe donc :
  - les courses dont il connaît déjà la route et les temps intermédiaires, parce qu'elles ont été faites ici ou lues sur l'autre site *(0.39)* ;
  - les temps qu'un joueur a battus depuis sur le même site ;
  - les replays faits avant la dernière mise à jour du circuit, qui ne comptent plus dans les [records de TMX](records.md) *(0.39)*.
- Un replay n'est jamais demandé deux fois, même s'il n'existe pas ou après une relance. Sans réponse du site, Warden essaie encore le lendemain, au plus tôt.
- Les replays de TMX lus avant la 0.37, quand Warden ne gardait pas la route, sont relus une fois.
- Un record de tmrpg.com qui a le même temps sur Dedimania n'est pas demandé : le site l'a pris là, sans replay. Sauf si Warden l'y a envoyé, ou s'il est sur TMX. C'est pareil quand un joueur s'y compare. *(0.40)*
- Un refus arrête tout pendant un jour au moins. Pour un replay, tmrpg.com répond aussi 403 quand il ne l'a pas : Warden reconnaît cette réponse à sa signature, et tout autre 403 est un refus. *(0.40)* Après cinq replays absents de suite, il n'en lit plus de lui-même pendant un jour. Les replays absents que des joueurs demandent pendant ce jour ne le prolongent pas, un refus si. *(0.41)*

## ManiaKarma

Avec `[servers.karma]`, la note vient de tous les serveurs inscrits. Le serveur s'y inscrit au premier appel. Son nom, les circuits et le login de chaque votant sont envoyés.
