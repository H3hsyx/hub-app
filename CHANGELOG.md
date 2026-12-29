# Journal des versions

Le format suit [Keep a Changelog](https://keepachangelog.com/fr/1.1.0/) et la numérotation
[Semantic Versioning](https://semver.org/lang/fr/). Le workflow de publication reprend la section de la version comme
notes de la release, affichées par Hub au moment de proposer la mise à jour.

## [1.1.1] - 2026-12-29

- Correction du démarrage normal et de la relance après mise à jour. Le mode essai reste accessible séparément avec --essai.
- Si la version 1.1.0 affiche un message de développement, fermez Hub et remplacez manuellement Hub.exe par la version 1.1.1. Conservez Hub.exe.old.

## [1.1.0] - 2026-12-29

### Modifié

- Hub est entièrement réécrit en Rust natif (Direct2D, DirectWrite, DirectComposition) à la place de C#/WPF : un
  `Hub.exe` de quelques mégaoctets au lieu de plusieurs dizaines, démarrage plus rapide, mémoire bien plus basse hub
  fermé.
- Nouveau matériau « verre fumé » (Liquid Glass) sur les widgets, les réglages, les menus et la barre d'outils :
  réfraction sur la carte graphique, reflets localisés, boutons ronds en verre optique.
- Les réglages, widgets et profils de la version 1.0.x sont repris tels quels (`%APPDATA%\Hub\layout.json`).

### Ajouté

- Widgets Discord (widget public du serveur), Tapo LED (ruban L900 sur le réseau local), Photos, Rappels, Horloges du
  monde, Batteries et Fichiers.
- Configurateur Tapo (`Hub-Tapo.zip`) : identifiants vérifiés puis chiffrés (DPAPI) sur le PC.
- Publication automatique par GitHub Actions, avec empreinte SHA-256 vérifiée.

### Retiré

- Le widget Musique n'est plus proposé dans « Ajouter » (Spotify le remplace) ; les cartes déjà posées restent.

## [1.0.3]

### Ajouté

- Numéro de version en bas des réglages du hub.

## [1.0.2]

### Modifié

- La mise à jour est proposée dans une petite fenêtre à l'ouverture du hub.
- Bouton « Désinstaller Hub » dans les réglages ; le bouton fermer en bas à gauche est retiré.
- Clic du milieu par défaut pour le geste d'ouverture.

## [1.0.1]

### Modifié

- Bouton de la barre des tâches caché par défaut ; « Quitter Hub » dans les réglages.

## [1.0.0]

- Première version publique (C#/WPF).

[1.1.0]: https://github.com/H3hsyx/hub-app/compare/v1.0.3...v1.1.0
[1.0.3]: https://github.com/H3hsyx/hub-app/releases/tag/v1.0.3
[1.0.2]: https://github.com/H3hsyx/hub-app/releases/tag/v1.0.2
[1.0.1]: https://github.com/H3hsyx/hub-app/releases/tag/v1.0.1
[1.0.0]: https://github.com/H3hsyx/hub-app/releases/tag/v1.0.0
