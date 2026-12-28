<p align="center"><img src="docs/logo.svg" width="110" alt="Logo de PresenceLoop"></p>
<h1 align="center">PresenceLoop - Rich Presence Discord personnalisée (RPC)</h1>
<p align="center">Affichez ce que vous voulez sur votre profil Discord : vos textes, images, GIF, minuteurs et boutons.<br>
Gratuit et open source, pour Windows et Mac. Pas besoin de compte développeur.</p>
<p align="center">
<a href="https://github.com/yoan-gilliand/PresenceLoop-Discord-RPC/releases/latest"><img src="https://img.shields.io/github/v/release/yoan-gilliand/PresenceLoop-Discord-RPC?label=t%C3%A9l%C3%A9charger&color=6FC795&labelColor=161616&style=for-the-badge" alt="Télécharger la dernière version"></a></p>
<p align="center"><a href="docs/guide.fr.md">Guide</a> · <a href="#questions">Questions</a> · <a href="README.md">English</a></p>

![PresenceLoop, une app de Rich Presence Discord : quatre statuts avec interrupteurs, la carte Discord au milieu, tous les réglages à droite](docs/screenshot.png)

## Démarrer

| | À télécharger dans la [dernière version](https://github.com/yoan-gilliand/PresenceLoop-Discord-RPC/releases/latest) | Ensuite |
|---|---|---|
| **Windows** 10, 11 | `PresenceLoop.exe` | Lancez-le. Il n'y a rien à installer. |
| **Mac** macOS 13 ou plus | `PresenceLoop-mac.zip` | Ouvrez-le et déplacez l'app dans Applications. Le premier lancement est bloqué : autorisez-le dans **Réglages Système > Confidentialité et sécurité > Ouvrir quand même**. |

1. Ouvrez Discord sur le même ordinateur.
2. Cliquez sur votre carte et écrivez.
3. Vos amis le voient tout de suite, sur ordinateur ou téléphone.

## Ce qu'on peut faire

- **Plusieurs statuts à la fois.** Chacun a son interrupteur. Allumez-en jusqu'à trois : les trois s'affichent sur votre profil. Discord n'accepte qu'un seul **Joue à** parmi eux.
- **Ou l'un après l'autre.** Mettez-en sur **À son tour** : ils partagent une seule carte et alternent, de toutes les 5 secondes à une fois par jour.
- **Images et GIF** à partir d'un lien, avec une deuxième petite image par-dessus.
- **Joue à, Écoute, Regarde ou Participe à**, avec votre propre titre.
- **N'importe quel minuteur** : compte à rebours, barre de progression, ou un nombre comme 627:17:36.
- **Deux boutons** qui ouvrent vos liens.
- **Texte dynamique** : l'heure, le temps restant avant une date, votre batterie, une phrase au hasard...
- **Seulement au bon moment** : avec une app, à certaines heures, certains jours.
- **9 langues**, thèmes sombre et clair.

![Choisir une image, écrire sur la carte, régler le minuteur, décider quand il s'affiche](docs/how.png)

<details><summary><b>Voir sur Mac</b></summary>

![PresenceLoop sur macOS](docs/screenshot-mac.png)

</details>

## Questions

**Faut-il créer une application Discord ?**
Non. Tout marche dès l'ouverture. Vous pouvez quand même utiliser votre propre identifiant d'application si vous en avez un.

**Est-ce sûr ?**
L'app ne demande jamais votre token ni votre mot de passe Discord. Elle parle à l'app Discord de votre ordinateur comme le font les jeux, n'envoie aucune statistique, et tout son code est ici. [Tout ce à quoi elle se connecte](docs/guide.fr.md#ce-quelle-touche)

**Est-ce lourd ?**
Non. C'est une petite app native, sans navigateur caché. Elle dort quand il n'y a rien à changer.

**Pourquoi je ne vois pas mes propres boutons ?**
Discord vous les cache. Vos amis les voient.

**Rien ne s'affiche sur mon profil ?**
Activez le partage d'activité dans les réglages **Confidentialité de l'activité** de Discord, et vérifiez que l'app Discord est ouverte sur le même ordinateur. Le site web ne suffit pas.

**Je viens de CustomRP. Je peux garder mes presets ?**
Oui, déposez le fichier `.crp` sur la fenêtre.

La suite dans le [guide](docs/guide.fr.md) : texte dynamique, règles, raccourcis, ligne de commande, compilation.

## Aider

Un bug, une idée ? [Ouvrez une issue](https://github.com/yoan-gilliand/PresenceLoop-Discord-RPC/issues/new/choose). Et si PresenceLoop vous plaît, une étoile aide les autres à le trouver.

## Licence

[MIT](LICENSE). Projet indépendant, sans lien avec Discord Inc.
