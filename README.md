# Hub

Un hub plein écran pour Windows 10 et 11 : fond flou en verre, widgets déplaçables et configurables (horloge et météo, Spotify et musique, YouTube, Twitch, lanceur d'applis et de sites, notifications, Mon PC, minuteur, calendrier, notes…).

## Installer

1. Mets `Hub.exe` où tu veux (par exemple dans `Documents`), puis double-clique dessus.
2. Au premier lancement, le hub s'inscrit pour démarrer avec Windows et un message explique comment l'ouvrir.

Rien d'autre à installer : tout est dans le fichier.

Si Windows affiche « Windows a protégé votre ordinateur », clique sur **Informations complémentaires**, puis sur **Exécuter quand même**. Ce message apparaît parce que le fichier n'est pas signé.

## Utiliser

- **Ouvrir :** **Win+Alt+H**, ou le clic du milieu (la molette) maintenu sur le bureau en glissant vite à gauche puis à droite. Le bouton du geste se change dans les réglages. Un bouton dans la barre des tâches peut être ajouté dans les réglages du hub.
- **Quitter :** réglages du hub › « Quitter Hub ».
- **Fermer :** Échap, un clic dans le vide, ou ✕.
- **Widgets :** ＋ pour en ajouter, et un clic droit sur un widget pour ses réglages.
- **Déplacer et redimensionner :** passe en mode édition (bouton flèches ou touche **E**).
- **Modèles d'agencement :** bouton en haut à droite.

## Mises à jour

Une fois par jour, le hub regarde s'il existe une nouvelle version. Si c'est le cas, il demande s'il faut l'installer : il télécharge alors le nouveau `Hub.exe`, vérifie son empreinte, le met à la place de l'ancien et redémarre tout seul. On peut couper ces propositions dans les réglages du hub.

## Désinstaller

1. Dans les réglages du hub, décoche « Démarrer avec Windows ».
2. Quitte le hub : réglages du hub › « Quitter Hub ».
3. Supprime `Hub.exe`.
4. Si tu veux aussi effacer tes réglages, supprime le dossier `%APPDATA%\Hub`.

## Développer

```powershell
dotnet test
```

Pour publier une nouvelle version, il faut le GitHub CLI connecté au compte :

```powershell
.\publier-version.ps1 1.1.0 "Ce qui change"
```
