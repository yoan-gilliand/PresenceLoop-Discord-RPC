<p align="center"><img src="docs/logo.svg" width="120" alt="Logo de PresenceLoop"></p>
<h1 align="center">PresenceLoop - Statut Discord personnalisé (Rich Presence, RPC)</h1>
<p align="center"><b>Une toute petite application Discord RPC pour Windows et Mac.</b><br>
Profils, rotation, texte dynamique et règles automatiques. Sans télémétrie, sans jeton Discord, sans Electron.</p>
<p align="center"><a href="README.md">Read in English</a></p>

![PresenceLoop, gestionnaire de Rich Presence Discord (RPC) pour Windows et macOS](docs/screenshot.png)

<details><summary>macOS</summary>

![PresenceLoop sur macOS](docs/screenshot-mac.png)

</details>

## Démarrer

1. Prenez la [dernière version](https://github.com/yoan-gilliand/PresenceLoop-Discord-RPC/releases/latest) :
   - **Windows 10 et 11 (64 bits) :** téléchargez `PresenceLoop.exe` et lancez-le.
   - **macOS 13 ou plus récent (Apple silicon et Intel) :** téléchargez `PresenceLoop-mac.zip`, ouvrez-le et placez PresenceLoop dans Applications. L'application n'est pas enregistrée chez Apple, donc le premier lancement est bloqué : allez dans **Réglages Système > Confidentialité et sécurité**, puis choisissez **Ouvrir quand même**.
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
- **Réglages :** `%APPDATA%\PresenceLoop\PresenceLoop.ini` sous Windows, `~/Library/Application Support/PresenceLoop/PresenceLoop.ini` sur Mac. Sous Windows, pour une version portable, placez un fichier `PresenceLoop.ini` à côté du programme.
- **Démarrage :** une entrée de registre sous Windows ou un élément d'ouverture sur Mac, seulement si vous l'activez.
- **Programmes ouverts :** leur nom seulement, et seulement si un profil a une règle de programme.

## Compiler

**Mac :** installez [Rust](https://rustup.rs) et les outils en ligne de commande de Xcode, puis lancez `mac/build.sh`.

**Windows :** installez [Rust](https://rustup.rs) et MinGW-w64, puis :

    cargo test --target x86_64-pc-windows-gnu
    cargo build --release --target x86_64-pc-windows-gnu

## Publier une version

Changez `version` dans `Cargo.toml`, lancez `cargo build` une fois pour mettre `Cargo.lock` à jour, puis envoyez. Ouvrez ensuite **Actions > Release > Run workflow**. Windows et Mac sont compilés et publiés ensemble, et chaque copie installée proposera la mise à jour.

## Licence

[MIT](LICENSE)

---

PresenceLoop est un projet indépendant, sans lien avec Discord Inc. CustomRP est un autre projet, de son propre auteur.
