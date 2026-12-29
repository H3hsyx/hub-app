# Hub

Hub est un tableau de bord plein écran pour Windows 10 et 11. Il s'ouvre d'un raccourci ou d'un geste de la souris
au-dessus du bureau, sur un fond flouté en verre fumé, avec des widgets que l'on place, redimensionne et règle à sa
guise.

Hub est écrit en Rust natif (Direct2D, DirectWrite, DirectComposition) : un seul `Hub.exe` de quelques mégaoctets, sans
installation ni environnement d'exécution, très peu de mémoire hub fermé.

## Widgets

Horloge, Horloge et météo, Météo, Spotify et Paroles, YouTube, Twitch, Discord, Lanceur, Applications, Sites favoris,
Notifications, Mon PC, Volume et système, Minuteur, Calendrier, Notes rapides, Photos, Rappels, Horloges du monde,
Batteries, Fichiers et Tapo LED.

## Installer

1. Télécharge `Hub.exe` depuis la [dernière version](https://github.com/H3hsyx/hub-app/releases/latest).
2. Mets-le où tu veux (par exemple dans `Documents`), puis double-clique dessus.
3. Au premier lancement, Hub s'inscrit pour démarrer avec Windows et explique comment l'ouvrir.

Le fichier n'est pas signé : si Windows affiche « Windows a protégé votre ordinateur », clique sur
**Informations complémentaires**, puis sur **Exécuter quand même**. Pour vérifier le fichier, compare son empreinte avec
`Hub.exe.sha256` :

```powershell
(Get-FileHash .\Hub.exe -Algorithm SHA256).Hash.ToLower()
```

## Utiliser

- **Ouvrir :** **Win+Alt+H**, ou le clic du milieu maintenu sur le bureau en glissant vite à gauche puis à droite
  (le bouton du geste se change dans les réglages).
- **Fermer :** Échap, un clic dans le vide ou ✕. **Quitter :** réglages du hub › « Quitter Hub ».
- **Widgets :** ＋ pour en ajouter ; clic droit sur un widget pour ses réglages (carte, texte, options).
- **Déplacer et redimensionner :** mode édition (bouton flèches ou touche **E**).
- **Modèles d'agencement :** bouton en haut à droite.

Les réglages et la disposition sont enregistrés dans `%APPDATA%\Hub\layout.json`, sur ton PC uniquement.

## Intégrations externes

Aucune clé n'est fournie avec Hub : chaque utilisateur se sert de ses propres comptes. Les secrets (jetons Spotify,
secret Twitch, identifiants Tapo) sont chiffrés avec DPAPI pour la session Windows en cours et ne quittent jamais le PC.

| Intégration | Ce qu'il faut |
|---|---|
| Météo, Horloge et météo | Rien : [Open-Meteo](https://open-meteo.com), sans compte. Indique la ville dans les options. |
| Paroles | Rien : [LRCLIB](https://lrclib.net). |
| YouTube | Rien : les noms ou liens des chaînes dans les options, sans clé d'API. |
| Discord | Le widget public du serveur activé (Paramètres du serveur › Widget), puis l'identifiant du serveur ou le lien d'un salon. |
| Spotify | Une application sur le [tableau de bord développeur Spotify](https://developer.spotify.com/dashboard). |
| Twitch | Une application sur la [console développeur Twitch](https://dev.twitch.tv/console). |
| Tapo LED (ruban L900) | Le configurateur Tapo, voir plus bas. |

### Spotify

1. Crée une application sur le tableau de bord développeur Spotify, avec l'API **Web API**.
2. Ajoute l'URI de redirection `http://127.0.0.1:43821/callback` (le bouton des options du widget la copie).
3. Colle le **Client ID** dans les options du widget Spotify, puis clique sur **Se connecter**.

La connexion utilise PKCE : aucun secret client n'est nécessaire. Seules les autorisations de lecture
(`user-read-playback-state`, `user-read-currently-playing`) sont demandées.

### Twitch

Crée une application sur la console développeur Twitch (URL de redirection `http://localhost`, catégorie au choix),
puis colle son **Client ID** et un **secret client** dans les options du widget Twitch, avec les chaînes à suivre.

### Tapo LED

Le widget pilote un ruban Tapo L900 sur le réseau local, via [python-kasa](https://github.com/python-kasa/python-kasa).

1. Dans l'application Tapo : Moi › Services tiers › active la **compatibilité tierce**.
2. Installe [uv](https://docs.astral.sh/uv/) : `winget install astral-sh.uv`.
3. Télécharge `Hub-Tapo.zip` depuis la dernière version, décompresse-le, puis lance :

   ```powershell
   powershell -ExecutionPolicy Bypass -File .\Configurer-Tapo.ps1
   ```

Le script installe Python et python-kasa dans `%LOCALAPPDATA%\Hub-Tapo`, cherche le ruban, demande son adresse IPv4
locale et les identifiants du compte TP-Link, les vérifie, puis les enregistre chiffrés (DPAPI) dans ce dossier.
Ils ne sont jamais passés en argument, ni dans une variable d'environnement, ni dans un journal, et seules les adresses
de réseau privé sont acceptées.

## Mises à jour

Une fois par jour, Hub consulte la dernière version publiée sur GitHub. S'il y en a une plus récente, il propose de
l'installer : il télécharge le nouveau `Hub.exe`, vérifie son empreinte SHA-256, le met à la place de l'ancien (gardé à
côté en `Hub.exe.old`) et redémarre. Si la nouvelle version ne démarre pas, l'ancienne est remise automatiquement.
Les widgets, profils et réglages sont conservés. Ces propositions se coupent dans les réglages du hub.

## Désinstaller

Réglages du hub › **Désinstaller Hub** : retire le démarrage avec Windows, les raccourcis, l'identifiant de
notifications et, si tu le choisis, tes réglages. Supprime ensuite `Hub.exe`. Le dossier `%LOCALAPPDATA%\Hub-Tapo`
(configurateur Tapo) se supprime à la main.

## Compiler

Il faut Windows 10 ou 11 et [Rust](https://rustup.rs) (édition 2021, Rust 1.85 ou plus récent, cible MSVC).

```powershell
cargo build --release --locked
```

L'exécutable est produit dans `target\release\Hub.exe`. Vérifications :

```powershell
cargo fmt --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
python -B -m unittest test_tapo   # depuis crates\hub\src
```

`target\release\Hub.exe --essai` lance un hub d'essai sur une copie du profil (raccourci Win+Alt+J), sans toucher aux
vrais réglages ni au démarrage avec Windows.

### Organisation

| Dossier | Rôle |
|---|---|
| `crates/hub-core` | Logique pure : profil, disposition, widgets, mises à jour (testée sans Windows). |
| `crates/hub-sys` | Couche Windows : instance unique, démarrage, notifications, capteurs, audio, HTTP, mise à jour. |
| `crates/hub-render` | Rendu : Direct2D, DirectWrite, matériau verre fumé, widgets, dialogues. |
| `crates/hub` | L'exécutable `Hub.exe`. |

## Publier une version

1. Monte la version dans `Cargo.toml` (`[workspace.package] version`), puis `cargo update --workspace --offline`.
2. Ajoute la section correspondante dans `CHANGELOG.md`.
3. Fusionne dans `main`, puis pousse le tag : `git tag v1.2.0` puis `git push origin v1.2.0`.

Le workflow `Release` vérifie les tests, refuse un tag qui ne désigne pas un commit de `main`, une version qui ne
correspond pas au tag ou qui n'est pas supérieure à la dernière publiée (et ne publie rien s'il ne peut pas la lire), compile `Hub.exe` sans chemin local, produit `Hub.exe.sha256` et `Hub-Tapo.zip`, contrôle
l'empreinte, puis publie la release avec les notes du CHANGELOG.
