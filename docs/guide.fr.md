# Guide de PresenceLoop

[English](guide.md) · [Retour au début](../README.fr.md)

## Images

Collez un lien vers une image ou un GIF. Les images déjà utilisées restent dans le sélecteur. Pour en retirer une, passez dessus et cliquez sur la croix ; les statuts qui l'utilisent la gardent.

- Discord n'accepte que des liens : un fichier de votre ordinateur doit d'abord être en ligne.
- Les liens copiés depuis une conversation Discord ne marchent plus après un jour.
- Pour utiliser des fichiers envoyés sur Discord, créez votre propre application sur le [portail développeur](https://discord.com/developers/applications), ajoutez-les dans **Rich Presence > Art Assets**, puis collez son **Application ID** (jamais un token ni un secret) dans **Plus d'options > ID d'app Discord**. Ils apparaissent alors dans le sélecteur.
- L'aperçu ne sait pas afficher tous les formats, comme le WebP sur Windows. Discord peut quand même l'afficher.

## Votre bannière

Discord ne donne pas votre bannière aux apps, donc l'aperçu montre un flou de votre photo de profil. Cliquez sur la bannière pour utiliser la vraie : Discord s'ouvre dans votre navigateur et demande votre accord pour lire votre profil de base. PresenceLoop pose une seule question, rend l'accès et ne garde que l'adresse de la bannière. Si vous changez de bannière, appuyez à nouveau sur le bouton.

Discord ne permet pas de lire votre statut personnalisé (la bulle de texte) ni si vous êtes en ligne : l'aperçu ne peut donc pas les montrer.

## Plusieurs statuts

| Souris | Clavier | Action |
|---|---|---|
| Clic | Entrée | L'afficher |
| Case à cocher | Espace | Ajouter au défilement ou en retirer |
| Glisser | Alt+Haut / Alt+Bas | Changer l'ordre |
| Clic droit | Touche Menu | Toutes les actions |
| | F2, Ctrl+D, Suppr | Renommer, dupliquer, supprimer |

La colonne clavier concerne Windows.

**Défilement auto** affiche les statuts cochés à tour de rôle. Utilisez − et +, ou cliquez sur la durée et tapez `45`, `1m30` ou `2h` (5 secondes au minimum). Il attend pendant que vous modifiez le statut affiché.

Dans **Plus d'options**, **L'afficher seulement** lie un statut à une app, à des heures ou à des jours. Cochez seulement les jours voulus ; aucun coché veut dire n'importe quel jour, et une nuit comme 22:00-02:00 appartient au jour où elle commence. En dehors, il reste caché et **Défilement auto** le saute. Quand son moment arrive, il s'affiche tout seul : un statut lié à une app passe toujours en premier, un statut lié à des heures ou des jours continue d'alterner s'il est coché pour **Défilement auto**. Si plusieurs correspondent, le plus haut dans la liste gagne. **Afficher** l'emporte jusqu'à ce que la situation change.

## Ce que Discord affiche

Vérifié dans l'app Discord sur Mac en décembre 2026 :

| | Joue à | Écoute | Regarde | Participe à |
|---|---|---|---|---|
| Lignes sous le titre | 3 | 3 | 2 | 3 |
| Minuteur qui monte | oui | oui | oui | oui |
| Compte à rebours | oui | non | oui | oui |
| Barre de progression | non | oui | oui | non |
| Taille du groupe | oui | non | non | non |

- Discord affiche toujours un minuteur. **Bloqué à 0:00** est ce qui se rapproche le plus de « aucun ».
- Sans image, il montre l'icône de votre app Discord.
- Dans la liste des membres, votre statut personnalisé prend la place du texte sous votre nom.
- Discord refuse les autres types, comme Streaming.

## Texte dynamique

Utilisez **Insérer un texte dynamique**, ou tapez : `{time}` `{time12}` `{date}` `{weekday}` `{day}` `{month}` `{year}` `{greeting}` `{cpu}` `{ram}` `{battery}` `{uptime}` `{shown}` `{countdown:2027-12-25}` `{days:2027-12-25}` `{since:2020-01-01}` `{random:un|deux|trois}`

## Venir de CustomRP

Enregistrez votre preset dans CustomRP, puis déposez le fichier `.crp` sur la fenêtre. Quittez CustomRP avant, pour ne pas afficher deux statuts.

## Rien ne s'affiche ?

Activez le partage d'activité dans les réglages de confidentialité des activités de Discord. Discord vous cache vos propres boutons ; vos amis, eux, les voient.

## Ligne de commande (Windows)

`--profile "Nom"`, `--next`, `--on`, `--off`, `--toggle`, `--quit`, `--tray`. Ces options pilotent la copie déjà ouverte.
`--instance Nom` lance une copie séparée avec ses propres réglages, pour afficher un deuxième statut.

## Ce qu'elle touche

- **L'app Discord :** le canal local `discord-ipc-N`. Aucun token n'est demandé.
- **Images :** quand la fenêtre est ouverte, l'aperçu charge vos liens d'images depuis leurs sites, et votre photo de profil et vos images envoyées depuis Discord. Désactivez **Charger les images** pour l'éviter.
- **Mises à jour :** si **Chercher les mises à jour** est activé, l'app lit la dernière version de ce projet sur GitHub au lancement, toutes les six heures et quand vous ouvrez la fenêtre. Une nouvelle version est proposée dès l'ouverture de la fenêtre. Elle ne télécharge et ne remplace le programme que si vous appuyez sur **Mettre à jour**, après avoir vérifié le fichier avec le SHA-256 publié.
- **Réglages :** `%APPDATA%\PresenceLoop\PresenceLoop.ini` sur Windows, `~/Library/Application Support/PresenceLoop/PresenceLoop.ini` sur Mac. Sur Windows, pour une version portable, mettez un fichier `PresenceLoop.ini` à côté du programme.
- **Démarrage :** une entrée dans la clé `Run` de votre utilisateur Windows, ou un élément d'ouverture sur Mac, seulement si vous l'activez.
- **Programmes ouverts :** leurs noms, pour les règles liées à une app, et les titres des fenêtres seulement pour lister les apps ouvertes quand vous en choisissez une.

Pour la supprimer, désactivez **Démarrer avec l'ordinateur**, quittez, puis supprimez le programme et son dossier de réglages.

Pour compiler, changer l'application Discord intégrée ou publier une version, voir le [guide anglais](guide.md#build-it-yourself).
