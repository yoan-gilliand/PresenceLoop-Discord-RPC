<p align="center"><img src="docs/logo.svg" width="120" alt="Logo de PresenceLoop"></p>
<h1 align="center">PresenceLoop</h1>
<p align="center"><b>Un statut Discord (Rich Presence) personnalisé pour Windows, dans une toute petite application.</b><br>
Profils, rotation, texte dynamique et règles automatiques. Sans télémétrie, sans jeton Discord, sans installation.</p>
<p align="center"><a href="README.md">Read in English</a></p>

![PresenceLoop, gestionnaire de Rich Presence Discord pour Windows](docs/screenshot.png)

## Démarrer

1. Téléchargez `PresenceLoop.exe` depuis la [dernière version](https://github.com/yoan-gilliand/PresenceLoop/releases/latest) et lancez-le. Il n'y a rien à installer.
2. Cliquez sur **Get an Application ID**, créez une application sur le portail Discord et copiez son **Application ID** (jamais un jeton ni un secret).
3. Collez l'identifiant, remplissez ce que vous voulez, puis cliquez sur **Save and show**. L'application Discord doit être ouverte.

Si rien n'apparaît, activez le partage d'activité dans les paramètres de confidentialité de Discord.

## Profils

| Souris | Clavier | Action |
|---|---|---|
| Clic | Haut / Bas | Modifier |
| Double-clic, ou bouton lecture | Entrée | Afficher maintenant |
| Icône aux deux flèches | | Ajouter à la rotation ou retirer |
| Glisser | Alt+Haut / Alt+Bas | Réordonner |
| Clic droit | Touche Menu | Toutes les actions |
| | F2, Ctrl+D, Suppr | Renommer, dupliquer, supprimer |

Activez **Rotation** sous la liste pour alterner entre les profils marqués. Dans **When to show**, un profil peut s'afficher tout seul avec un programme, ou à certaines heures et certains jours (en anglais : `Mon-Fri`). Un choix manuel passe avant les règles jusqu'à ce que la situation change.

Pour reprendre un préréglage CustomRP : **+** puis **Import**, ou déposez le fichier `.crp` sur la fenêtre. Quittez CustomRP avant, sinon deux statuts s'affichent.

## Ce que le programme touche

- **Discord :** uniquement le canal local de l'application.
- **Mises à jour :** si **Check for updates** est activé, le programme consulte la dernière version sur GitHub au lancement, puis une fois par jour. Il ne télécharge et ne remplace rien avant votre clic sur **Update**, et vérifie le fichier (SHA-256).
- **Réglages :** `%APPDATA%\PresenceLoop\PresenceLoop.ini`. Pour une version portable, placez un fichier `PresenceLoop.ini` à côté du programme.
- **Registre :** une seule entrée, et seulement si **Start with Windows** est activé.
- **Programmes ouverts :** leur nom seulement, et seulement si un profil a une règle de programme.

## Compiler

Installez [Rust](https://rustup.rs) et MinGW-w64, puis :

    cargo test --target x86_64-pc-windows-gnu
    cargo build --release --target x86_64-pc-windows-gnu

## Publier une version

Changez `version` dans `Cargo.toml`, lancez `cargo build` une fois pour mettre `Cargo.lock` à jour, puis envoyez. Ouvrez ensuite **Actions > Release > Run workflow**. Chaque copie installée proposera la mise à jour.

## Licence

[MIT](LICENSE)

---

PresenceLoop est un projet indépendant, sans lien avec Discord Inc. CustomRP est un autre projet, de son propre auteur.
