# Migration de Hub vers Rust natif

Journal de bord de la migration. **À lire en premier par toute nouvelle session** : il dit où on en est,
ce qui est vérifié, et quelle est la prochaine étape.

- Branche : `migration/rust-native` (dépôt `H3hsyx/hub-app`).
- `main` reste la version C# en service ; rien n'est publié depuis cette branche tant que les critères
  de la section « Validation avant publication » ne sont pas tous remplis.
- Règle de fond : aucune perte de fonctionnalité, de données ou de qualité visuelle. En cas de conflit
  entre optimisation et qualité, la qualité gagne.

---

## 1. État actuel (mis à jour à chaque phase)

| Phase | Contenu | État |
|---|---|---|
| 0 | Outils, branche, mesures de référence, ce document | ✅ fait (mesures « hub ouvert » encore à faire, voir §6) |
| 1 | `hub-core` : profil, stockage, géométrie, magnétisme, historique, modèles, animations (calculs), geste, mises à jour (analyse), couleurs, styles de texte, DPAPI | ✅ fait, 70 tests Rust + 2 tests C# de compatibilité |
| 2 | `hub-sys` : instance unique, démarrage auto, désinstallation, notifications Windows, raccourci global, crochet souris, mise à jour (WinHTTP, SHA-256, remplacement) et **retour arrière automatique** | ✅ fait, 16 tests + 3 tests réels contre GitHub |
| 3 | Moteur de rendu : effets, courbes d'animation, fenêtre à l'écran (DirectComposition), capture, boucle d'animation, texte, icônes | ✅ fait, comparé à WPF et mesuré (§6) |
| 4 | Hub : fenêtre principale, cartes, mode édition, boîtes de dialogue, geste, raccourci, bouton de barre des tâches | ✅ fait : tout `HubWindow`, `WidgetHost`, `TaskbarButton`, `GestureController`, `App` et les 7 boîtes de dialogue ; seuls les onglets « Texte » et « Options » des réglages d'une carte attendent les widgets |
| 5 | Widgets, un par un (voir §3) | ⏳ prochaine étape |
| 6 | Parité visuelle (captures de référence + comparaison automatique), mesures, tests prolongés | à faire |
| 7 | Publication : script Rust, mise à jour depuis la 1.0.x C#, retour arrière, suppression du code C# | à faire |

**Prochaine étape à effectuer : phase 5 — les widgets, un par un** (méthode en §7).

Fin de phase 4 : bouton de la barre des tâches (option, image confiée à Windows, aucun appareil graphique gardé),
changement de résolution / de zoom / d'écran pendant que le hub est ouvert (il se refait sur l'écran actuel).

Fait aussi : fenêtre de réglages d'une carte (clic droit > Réglages), onglet « Carte » complet (verre liquide, fond par
pastille ou code #RRGGBB, transparence, coins, bordure, ombre), appliqué en direct, Annuler / ✕ / Échap remettent tout
exactement (instantané), Enregistrer sauvegarde ; même taille et même rendu que la vraie fenêtre C# (comparée).
Les onglets « Texte » (parties définies par chaque widget) et « Options » (vue propre à chaque widget) seront branchés
avec les widgets en phase 5 : le moteur a déjà les onglets, lignes étiquette/réglage, curseurs avec valeur et couleurs.

Fait depuis : petit moteur de formulaires (`hub-render/ui.rs` : piles, marges, alignements WPF dont le centrage d'un
élément de largeur fixe, textes avec retour à la ligne, curseurs, cases, listes déroulantes, champs, boutons, zones
dessinées) et les boîtes de dialogue décrites ligne à ligne dans `hub-render/forms.rs` : **réglages du hub** (tous les
réglages, niveau de qualité qui règle les curseurs, Quitter, Désinstaller), **désinstallation** (en essai : rien n'est
retiré), **modèles** (essai en direct derrière la fenêtre, Annuler remet tout), **mise à jour** (vérification 15 s puis
24 h, question à l'ouverture, « plus tard » = 20 h, téléchargement, erreur affichée ; seulement hors mode essai).
Fenêtre interactive commune : `hub/form_window.rs` (glisser les curseurs, liste ouverte dessinée sous son champ,
saisie, Entrée / Échap, en-tête déplaçable). Les 4 fenêtres ont **exactement la taille** des fenêtres C# et passent la
comparaison (références rendues avec les vraies classes C#). 118 tests Rust, Hub.exe 1,1 Mo, 1,9 Mo au repos.

Fait depuis : curseurs ; sélecteur « Ajouter » (vraie fenêtre, recherche sans accents, Entrée, clic, molette, ✕, Échap,
en-tête déplaçable, barre de saisie qui clignote) ; menu du clic droit (Dupliquer, Mettre devant, Retirer ; « Réglages »
attend sa fenêtre). Références C# rendues avec les **vraies classes** `WidgetPicker` et `ContextMenu` et le vrai `Dark.xaml`
(test `ImagesDeReference_Dialogues`). Mesuré : le rembourrage du champ de texte WPF s'applique deux fois (champ de 41 px),
la liste a un rembourrage de 1 (modèle WPF par défaut). 117 tests Rust. Hub.exe : 0,82 Mo. Pas encore essayé à la main.

---

## 2. Architecture cible

```
Cargo.toml                 espace de travail
crates/
  hub-core/                logique pure, sans interface, 100 % testée (fait)
  hub-sys/                 Windows : mutex, registre, raccourcis, crochet souris, notifications, mise à jour, retour arrière (fait)
  hub-render/               D3D11 + D2D1.1 (effets) + WIC : verre, flou, réfraction, fond, progression (fait) ; DirectComposition + DirectWrite (à venir)
  hub-widgets/  (phase 5)  un module par widget ; partie « données » testée séparément du dessin
  hub/                     l'exécutable Hub.exe (0,66 Mo) : démarrage, raccourci, geste, fenêtre du hub (en cours)
src/Hub/ (C#)              conservé jusqu'à la validation complète, puis supprimé (phase 7)
```

Principes :
- **Une seule boucle de messages Win32**, rendu **événementiel** : rien n'est redessiné tant que rien ne bouge.
  Hub fermé = aucune minuterie de dessin, ressources GPU libérées, seuls le crochet souris, le raccourci,
  les notifications et les minuteurs utiles (minuteur, vérification des mises à jour) restent actifs.
- **Composition GPU** (DirectComposition) pour l'ouverture, la parallaxe et les animations de cartes :
  transformations et opacité animées par le compositeur, sans redessiner le contenu.
- **Un widget qui plante ne ferme pas le hub** : chaque widget s'exécute derrière `catch_unwind`
  (`panic = "unwind"` en release) et affiche une carte d'erreur, comme le `try/catch` du C#.
- **Données utilisateur** : même dossier `%APPDATA%\Hub`, même `layout.json`, mêmes clés, même chiffrement.

---

## 3. Inventaire du code C# (11 300 lignes, 62 fichiers ; tests : 2 500 lignes)

Légende : ✅ migré et testé · ⏳ en cours · — à faire

### Cœur (`src/Hub/Core`)
| Fichier C# | Rust | État |
|---|---|---|
| HubLayout.cs | `hub-core/layout.rs` | ✅ mêmes clés JSON, mêmes défauts |
| LayoutStore.cs | `hub-core/store.rs` (+ `lenient.rs`) | ✅ lecture tolérante, `.bak`, écriture atomique, blocage si illisible |
| WidgetSnapshot.cs, LayoutOps.cs | `hub-core/ops.rs` | ✅ |
| Geometry.cs, ScreenMath.cs | `hub-core/geometry.rs` | ✅ |
| Snapping.cs (+ LayoutHistory) | `hub-core/snapping.rs`, `history.rs` | ✅ |
| LayoutTemplates.cs | `hub-core/templates.rs` | ✅ |
| MotionMath.cs | `hub-core/motion.rs` | ✅ |
| GestureRecognizer.cs, GestureSurface.cs | `hub-core/gesture.rs` | ✅ |
| TextStyle.cs | `hub-core/text_style.rs`, `color.rs` | ✅ (parseur de couleurs équivalent à `ColorConverter` WPF : hex, `sc#`, 141 noms) |
| UpdateInfo.cs | `hub-core/update.rs` | ✅ |
| Secret.cs | `hub-core/secret.rs` | ✅ DPAPI, compatible .NET dans les deux sens (testé) |
| IWidget.cs (WidgetShape) | `hub-core/shape.rs` | ✅ ; les interfaces de widget viendront en phase 5 |
| Widgets/WidgetCatalog.cs (noms, tailles, icônes) | `hub-core/catalog.rs` | ✅ ; les fabriques de widgets en phase 5 |
| WidgetRegistry.cs | `hub-core/catalog.rs::find` | ✅ type inconnu ignoré à l'affichage, gardé dans le profil |

### Système (`src/Hub/Interop`) — phase 2
| Fichier C# | Rust | État |
|---|---|---|
| AutoStart.cs | `hub-sys/autostart.rs` | ✅ même valeur HKCU `Run\Hub` |
| Uninstaller.cs | `hub-sys/uninstall.rs` | ✅ même commande de nettoyage |
| Toasts.cs | `hub-sys/toast.rs` | ✅ même AUMID `Hub.Desktop`, XML validé par l'analyseur de Windows |
| MouseHook.cs | `hub-sys/mouse_hook.rs` | ✅ fil dédié, clics injectés ignorés, panique contenue |
| Updater.cs | `hub-sys/updater.rs`, `http.rs`, `sha256.rs`, `rollback.rs` | ✅ mêmes fichiers, mêmes messages ; + retour arrière |
| Native.cs | `hub-sys/native.rs` | ✅ écrans, curseur, barre des tâches, plein écran, mémoire, DPI, « ne pas déranger » ; ⏳ capture d'écran et placement des fenêtres en phase 3/4 (liés au rendu) |
| App.xaml.cs (instance unique) | `hub-sys/instance.rs` | ✅ même mutex `Local\Hub.SingleInstance`, attente 15 s après mise à jour |
| TaskbarButton.ParseHotkey / IsFullscreen | `hub-sys/hotkey.rs`, `native.rs` | ✅ noms de touches WPF -> touches virtuelles |

### Fenêtres et rendu (`src/Hub/Windows`, `Themes/Dark.xaml`) — phases 3 et 4
| Fichier C# | Rust | État |
|---|---|---|
| GlassTheme.cs | `hub-core/theme.rs` | ✅ |
| GlassBackdrop.cs | `hub-render/glass.rs` (`create_backdrop`) | ✅ écart max 2/255 avec WPF |
| GlassRefraction.cs (GlassPixels, GlassRefraction) | `hub-render/glass.rs` | ✅ même calcul, mêmes arrondis |
| LiquidGlassSurface.cs | `hub-render/glass.rs` (`draw_card`) | ✅ 6 scènes, écart moyen ≤ 0,18/255 |
| GlassProgressBar.cs (dessin) | `hub-render/progress.rs` | ✅ 4 scènes, écart moyen ≤ 0,02/255 ; clic/glisser en phase 4 |
| HubWindow.cs (fond flouté + assombri) | `hub-render/background.rs` | ✅ écart max 3/255 ; reste de HubWindow en phase 4 |
| HubMotion.cs, GlassMotion.cs (courbes, durées) | `hub-core/motion.rs` | ✅ formules WPF (Cubic, Quadratic, Elastic) ; boutons de verre en phase 4 |
| Icons.cs (tracés, `Stretch.Uniform`, trait 1,6 arrondi) | `hub-core/icons.rs`, `hub-render/icons.rs` | ✅ 30 icônes, 24 et 16 px |
| Texte des widgets (TextBlock, TextTrimming) | `hub-render/text.rs` (DirectWrite) | ✅ 7 cas : tailles 11 à 64, épaisseurs 300 à 700, italique, souligné, couleur, opacité, « … », Consolas |
| WidgetHost.cs (carte sans verre : fond, contour, ombre portée) | `hub-render/glass.rs::draw_plain_card` | ✅ 3 scènes, écart moyen ≤ 0,35/255 |
| App.xaml.cs (démarrage, instance, premier lancement, journal d'erreurs) | `hub/main.rs`, `hub/app.rs` | ✅ ; vérification des mises à jour avec sa fenêtre : à faire |
| Gestures/GestureController.cs | `hub/app.rs` (crochet, aperçu, rejeu) | ✅ appareil graphique démarré dès l'appui |
| HubWindow.cs : ouverture, fermeture, fond, cartes, apparition, parallaxe, boutons ronds, Échap, clic dans le vide | `hub/app.rs`, `hub/view.rs` | ✅ ; édition, ajout, modèles, réglages, annuler : à faire |
| WidgetHost.cs : reflet sous la souris (animé), mode édition (contour, chevauchement, croix, poignée, déplacer, redimensionner) | `hub/app.rs`, `hub/view.rs`, `hub-render/chrome.rs`, `glass::draw_highlight` | ✅ éléments comparés à WPF (contour, croix, poignée, barre) |
| HubWindow.cs : mode édition (barre, E, Échap, magnétisme + guides avec Alt pour placer librement, annuler / rétablir Ctrl+Z / Ctrl+Y / Ctrl+Maj+Z, glissement, retrait animé, sauvegarde après chaque changement) | `hub/app.rs` | ✅ ; curseurs (main, déplacer, redimensionner) : à faire |
| WidgetHost.cs (menu clic droit), TaskbarButton.cs, Dialogs.cs, Dark.xaml (reste), TextParts.cs (application), boutons de verre (GlassMotion.Button) | — | phase 4 (suite) |

Ce que fait le C# aujourd'hui (à reproduire fidèlement) :
- **Fond du hub** : capture de l'écran, puis flou (`BlurEffect`, rayon réglable 0–100, animé à l'ouverture) et assombrissement (`Dim`).
- **Verre des cartes** (`GlassBackdrop`) : la capture réduite (≤ 30 %, ≤ 768 px), prolongée en miroir puis floutée
  (rayon 90 × échelle) pour que les bords ne deviennent pas transparents ; une seule préparation par ouverture.
- **Réfraction** (`GlassPixels`/`GlassRefraction`) : échantillonnage bilinéaire de la capture floutée, calculé
  sur le processeur. En Rust : **même calcul dans un pixel shader** (effet Direct2D personnalisé),
  même résultat, sans charge processeur.
- **Ombres** : `DropShadowEffect` (rayon 24, profondeur 6, opacité 0,45) → effet Direct2D `Shadow` + transformation.

### Widgets (`src/Hub/Widgets`) — phase 5
| Widget / fichier | API Windows utilisée | État |
|---|---|---|
| Clock, ClockWeather, Weather (+ WeatherApi) | HTTP | — |
| Calendar | — | — |
| Timer (alerte) | notification Windows | — |
| Notes | — | — |
| Sites, Browsers | registre (navigateur par défaut) | — |
| Apps, Launcher, Icons | shell32/gdi32 (icônes) | — |
| System | IMMDevice (volume), powrprof, user32 | — |
| Pc | PDH (compteurs), kernel32 | — |
| Notifications | WinRT `UserNotificationListener` | — |
| Music | WinRT `GlobalSystemMediaTransportControls` | — |
| Spotify, SpotifyApi, Lyrics | WinRT GSMTC + API Spotify | — |
| AudioVisualizer | capture audio | — |
| YouTube, Twitch | HTTP | — |
| WidgetHttp, WidgetUi, TextParts, WidgetCatalog | — | — |

Toutes ces API sont accessibles depuis Rust avec `windows-rs` (y compris WinRT) : aucun composant n'a besoin
de rester en C# ni d'une WebView.

---

## 4. Technologies retenues et pourquoi

| Besoin | Choix | Raison |
|---|---|---|
| Langage | Rust stable (1.100) | demandé ; pas de ramasse-miettes, mémoire maîtrisée |
| Chaîne de compilation | **MSVC** (`x86_64-pc-windows-msvc`), Visual Studio Build Tools 2022 (C++) | la chaîne GNU a échoué (`dlltool` incomplet) ; MSVC est la cible de référence de `windows-rs`, CRT statique possible |
| API Windows | `windows-sys` (appels simples) puis `windows` (COM, WinRT, Direct2D) | bindings officiels Microsoft |
| Rendu | Direct3D 11 + Direct2D 1.1 + DirectComposition + DirectWrite + WIC | les seuls à offrir flou gaussien, ombres, shaders personnalisés, texte ClearType/variable fonts et composition animée par le GPU ; WPF repose lui-même sur DirectX : même qualité atteignable |
| JSON | `serde` + `serde_json` | lecture tolérante écrite à la main pour imiter `System.Text.Json` + le convertisseur du C# |
| HTTP | WinHTTP (`windows-sys`), une session pour tout le processus | TLS, certificats et proxy de Windows, aucune bibliothèque TLS embarquée ; testé sur le vrai téléchargement GitHub (78 Mo, redirections) |
| SHA-256 | CNG `BCryptHash` (Windows) | aucune bibliothèque de hachage embarquée |
| WinRT (notifications) | `windows` 0.61 | seule partie qui demande les projections WinRT ; Win32 via `windows-sys` 0.59 (appels directs, compilation rapide) |
| Identifiants | `uuid` v4 | même format que `Guid.ToString()` |
| Base64 | `base64` | format `dpapi:` identique |

Écartés : Electron/WebView (lourd), egui/iced/Slint (ne reproduisent pas le verre, le flou de la capture
ni la réfraction sans réécrire un moteur), GDI+ (pas d'accélération matérielle).

---

## 5. Données utilisateur (critique)

- Emplacement inchangé : `%APPDATA%\Hub\layout.json` (+ `layout-avant-rangement.json` écrit par les modèles).
- Format : mêmes noms de clés (PascalCase), mêmes valeurs par défaut, même ordre. Écrit avec `\n` et
  `616.0` au lieu de `\r\n` et `616` : **le C# relit ce fichier à l'identique** (test `RustCompatTests`).
- Lecture : tolère `null`, nombres/booléens à la place de textes, BOM UTF-8, UTF-8 invalide ; un fichier
  illisible (verrouillé) bloque toute écriture ; un fichier abîmé est copié en `layout.json.bak`.
- **Sauvegarde avant migration** : avant sa première écriture, la version Rust copie le profil C# dans
  `layout.avant-rust.json` (jamais écrasé ensuite). Retour arrière manuel : remettre ce fichier.
- Secrets (`dpapi:` + base64, DPAPI utilisateur, sans entropie) : relus tels quels ; jamais journalisés.
- Écriture atomique : fichier `.tmp`, vidé sur le disque, puis renommé (`MoveFileEx` avec remplacement).

Différences assumées (toutes plus tolérantes, aucune ne perd de donnée) :
- une valeur `null` dans `Options` est ignorée (le C# la gardait à `null`) ;
- un `Id` illisible ou un nombre `null` n'effacent plus toute la disposition (le C# repartait du défaut) ;
- les clés d'`Options` sont réécrites dans l'ordre alphabétique.

---

## 6. Mesures

### Avant (version C# en service, mesurée le 2026-12-15)
Hub C# installé (.NET 8, dépend du runtime installé), **hub fermé**, au repos,
PC 16 cœurs logiques, échantillon de 30 s :

| Mesure | Valeur |
|---|---|
| Mémoire de travail (Gestionnaire des tâches) | 18,4 Mo (la page est réduite quand le hub est fermé) |
| Octets privés (mémoire réellement réservée) | 106,1 Mo |
| Pic de mémoire de travail depuis le démarrage | 183,2 Mo |
| Processeur au repos | 265 ms sur 30 s = 0,055 % de la machine |
| Threads / handles | 15 / 1567 |
| Taille de la version distribuée (amis) | ~78 Mo (fichier unique autonome) |

Non encore mesuré (à faire avant la phase 6, sur le même PC, même profil) : hub **ouvert** (mémoire, processeur,
GPU), temps de démarrage, temps d'ouverture, fluidité des animations, mémoire après plusieurs heures.

### Ouverture du hub : C# contre fenêtre de démonstration Rust (mesuré le 2026-12-15)
Même PC, écran 2560×1440 à 100 %, même profil (9 cartes), même protocole : script `tools/mesure-ouverture.ps1`
(envoie le raccourci, chronomètre le premier changement visible de 5 points du fond, mesure la mémoire 1,2 s après,
ferme avec Échap, mesure 3 s après). Le C# était le hub réel (Win+Alt+H) ; le Rust, l'exemple `vitrine` (Win+Alt+J).

**Attention : la fenêtre Rust ne contient pas encore le contenu des widgets** (cartes de verre vides, pas de texte,
pas d'images). La comparaison de la mémoire « hub ouvert » est donc favorable au Rust tant que les widgets ne sont pas portés.

| Mesure | C# (WPF) | Rust (démonstration) |
|---|---|---|
| Jamais ouvert (après le démarrage) | 106 Mo privés (mesuré le matin) | **1,4 Mo privés**, 7,7 Mo de travail |
| Ouverture : premier changement visible (3 essais) | 465 / 404 / 362 ms | 452 (à froid) / 294 / 306 ms |
| Hub ouvert : mémoire privée | 630 / 650 / 659 Mo | 150 / 170 / 175 Mo |
| Hub ouvert : mémoire de travail | 165 / 143 / 146 Mo | 72 / 44 / 44 Mo |
| Refermé depuis 3 s : mémoire privée | 505 / 368 / 362 Mo | 119 / 132 / 136 Mo (appareil graphique gardé 30 s) |
| Fermé depuis 30 s | — | 40 Mo privés, 0,1 Mo de travail |
| Processeur, hub ouvert immobile | non mesuré | 0 % (aucune image dessinée) |
| Fluidité de l'animation d'ouverture | non mesurée | 108 à 150 images/s (une par rafraîchissement de l'écran) |

Deuxième mesure Rust, après les corrections (cache vidé, appareil créé pendant la capture), même protocole :

| Mesure | Rust avant | Rust après |
|---|---|---|
| Ouverture (3 essais) | 452 / 294 / 306 ms | 440 / 366 / 272 ms |
| Hub ouvert : mémoire privée | 150 / 170 / 175 Mo | 160 / 178 / 177 Mo |
| Refermé depuis 3 s : mémoire privée | 119 / 132 / 136 Mo | 137 / 140 / 133 Mo |
| Fermé depuis 30 s (appareil rendu) | 40 Mo | **25 Mo** |

Constat honnête : vider le cache Direct2D, qui gagnait 30 à 40 Mo dans le test automatique, ne change rien de mesurable
dans la vraie fenêtre (le pilote reprend cette mémoire) ; la mémoire après libération baisse de 40 à 25 Mo.
L'ouverture à froid gagne peu (440 contre 452 ms) : la création de l'appareil (184 ms) dépasse la capture (69 ms).
Les écarts d'un essai à l'autre (272 à 366 ms à chaud) sont du même ordre que les gains : il faudra plus d'essais.
Piste restante pour l'ouverture à froid : démarrer l'appareil graphique dès l'appui du geste (phase 4).

Mesures internes Rust (ouverture à froid) : capture 46 ms, verre dépoli 66 ms, 9 cartes 94 ms, première image 115 ms
après le raccourci. La première image est identique au bureau (l'animation part de « aucun flou ») : le premier
changement *visible* arrive pendant l'animation, pour les deux versions. Création de l'appareil graphique : 120 à 200 ms
(pas comptée ci-dessus à froid, d'où 452 ms).

Problèmes relevés par ces mesures, et ce qui en est ressorti (`examples/memoire.rs`, 12 ouvertures sans fenêtre) :
- « la mémoire monte à chaque ouverture » : **pas de fuite**. Elle monte pendant la première ouverture puis se stabilise
  (palier ~150 Mo appareil graphique gardé, identique de la 4e à la 12e ouverture). Ce palier est la mémoire du pilote
  graphique et les caches d'images intermédiaires de Direct2D. Corrigé en partie : `Gpu::clear_caches`
  (`ID2D1Device::ClearResources` + vidage des commandes) à la fin de l'animation et à la fermeture, -30 à -40 Mo.
  Par étape : capture seule ~90 Mo, + cartes ~17 Mo, + fond flouté animé ~55 Mo.
- après avoir rendu l'appareil graphique, 18 à 40 Mo restent selon ce qui a été dessiné : mémoire gardée par le pilote
  (NVIDIA) après destruction de l'appareil, hors de notre contrôle. Le mode de flou (vitesse / équilibré / qualité)
  ne change pas la mémoire (mesuré) ; parité inchangée (max 4/255 dans les trois modes).
- ouverture à froid : l'appareil graphique (120 à 200 ms) se crée maintenant sur un autre fil pendant la capture
  (`Gpu::new_in_background`). Dans le hub, il pourra aussi démarrer dès l'appui du geste. **À remesurer.**
- le C# garde 360 à 500 Mo privés une fois refermé après quelques ouvertures (106 Mo au démarrage).

---

## 7. Prochaine étape détaillée (phase 5 : les widgets)

Méthode, pour chaque widget (ordre conseillé : Horloge, Météo, Horloge et météo, Calendrier, Minuteur, Notes, Sites,
Applications, Lanceur, Volume et système, Mon PC, Notifications, Musique, Spotify, Paroles, YouTube, Twitch) :
1. Lire le fichier C# du widget et ses tests (`tests/Hub.Tests/Widgets/`), porter la partie « données » dans `hub-core`
   (ou un module `widgets`) avec ses tests.
2. Images de référence C# : le vrai widget dans un vrai `WidgetHost`, contenus figés (heure, données factices, pas de
   réseau), tailles compacte / moyenne / grande (Smart Resize), avec ses parties de texte.
3. Dessin Rust avec le moteur (`ui.rs` + texte + icônes), comparé ; parties de texte (`TextParts`) -> onglet « Texte » ;
   vue d'options -> onglet « Options » des réglages d'une carte.
4. Sources de données Windows (WinRT : musique, notifications ; WASAPI : visualiseur ; PDH : Mon PC…) sur des fils
   à part, arrêtées quand le hub est fermé (`Pause`/`Resume` du C#), sans travail quand le hub est fermé.
5. Un widget qui plante affiche une carte d'erreur, le hub continue.

## Ancienne étape (suite de la phase 4, faite)

Fait : crate `hub` (`Hub.exe`, 0,66 Mo). Garde de développement : sans `--essai` l'exe affiche un message et s'arrête ;
en mode essai il travaille sur une copie du profil (`%TEMP%\hub-essai\layout.json`, recopiée à chaque lancement),
mutex `Local\Hub.Essai`, raccourci Win+Alt+J, sans démarrage auto, notifications ni mises à jour : il tourne à côté du hub C#.
Attention : pendant qu'il tourne, c'est son crochet souris qui reçoit le geste du clic du milieu (installé en dernier).
Mesure à vide (hub jamais ouvert) : 1,7 Mo privés, 0,9 Mo de travail, 5 fils.

Fait aussi : reflet sous la souris (135/220 ms, dessiné par-dessus la carte gardée en cache) et mode édition complet
(voir l'inventaire). En mode essai, la sauvegarde écrit la copie `%TEMP%\hub-essai\layout.json`, jamais le vrai profil.
Références WPF du mode édition rendues avec `UseLayoutRounding` comme la fenêtre du hub.

À faire, dans l'ordre :
1. Curseurs (main sur les boutons, déplacer sur les cartes en édition, redimensionner sur la poignée).
2. Bouton « ajouter » et sélecteur de widgets (première boîte de dialogue).
3. Menu clic droit des cartes (Réglages, Dupliquer, Mettre devant, Retirer).
4. Boîtes de dialogue sombres (`Dark.xaml`, `Dialogs.cs`) avec références C# : réglages du hub, réglages d'un widget,
   ajout de widget, modèles, mise à jour (+ vérification 15 s puis 24 h), désinstallation.
5. Bouton de la barre des tâches (option), DPI qui change, écran retiré.

## Étape précédente (début de phase 4)

1. Crate `hub` (l'exécutable `Hub.exe`, `windows_subsystem = "windows"`, manifeste DPI par écran) : démarrage comme
   `App.xaml.cs` (retour arrière `rollback::on_start`, instance unique, premier lancement, démarrage auto, notifications,
   vérification des mises à jour 15 s puis toutes les 24 h, mémoire rendue après fermeture).
2. Raccourci global (`hotkey::parse` + `RegisterHotKey`) et geste (`mouse_hook` + `gesture::GestureRecognizer`, aperçu
   du fond pendant le glissé, rejeu du clic sinon) ; créer l'appareil graphique dès l'appui du geste.
3. Fenêtre du hub : fond, cartes de verre aux places du profil, apparition, parallaxe, fermeture (clic dans le vide, Échap),
   boutons ronds en haut à droite (modifier, ajouter, modèles, réglages, fermer).
4. Mode édition : déplacer / redimensionner avec magnétisme et guides, annuler / rétablir, dupliquer, mettre devant, retirer.
5. Boîtes de dialogue sombres (`Dark.xaml`, `Dialogs.cs`) : réglages du hub, réglages d'un widget, ajout de widget,
   modèles, mise à jour, désinstallation — chacune avec image de référence C#.
6. Widgets ensuite (phase 5), un par un ; d'ici là une carte vide affiche le nom du widget (jamais publié dans cet état).

## Ancienne étape (fin de phase 3, faite)

Fait : fenêtre plein écran DirectComposition (`surface.rs`), capture (`capture.rs`), boucle d'animation qui ne dessine
que pendant une animation, appareil graphique gardé 30 s après fermeture puis rendu (`Drop` de `Gpu` qui vide les
commandes : 76 -> 18 Mo), démonstration `examples/vitrine.rs`, mesures (§6).

À faire :
1. ✅ Mémoire à chaque ouverture : pas de fuite, palier réduit (voir §6). Remesurer avec `tools/mesure-ouverture.ps1`.
2. ✅ Ouverture à froid : appareil graphique créé en parallèle de la capture. Remesurer.
3. Texte (DirectWrite, « Segoe UI Variable Text ») et icônes (`Icons.cs`) avec leurs images de référence C#.

Anciennes consignes :
1. Fenêtre plein écran par écran (sans bordure, toujours au-dessus, hors barre des tâches), chaîne d'échange
   DirectComposition (`CreateSwapChainForComposition`, alpha prémultiplié), DPI par écran (Per-Monitor V2).
2. Capture de l'écran sous la souris (BitBlt comme `Native.CaptureScreen`) -> `ID2D1Bitmap1`.
3. Boucle d'animation pilotée par `DwmFlush`/vsync **seulement pendant une animation** ; aucune image sinon.
4. Démonstration hors du hub réel : ouvrir/fermer avec l'animation d'ouverture (flou 0 -> 40 en 240 ms, quadratique)
   et quelques cartes de verre sur la vraie capture ; mesurer mémoire, processeur, GPU et temps d'ouverture
   contre la version C# (mêmes conditions). **Demander l'accord avant de lancer une fenêtre plein écran sur le PC.**
5. Texte (DirectWrite, « Segoe UI Variable Text ») et icônes (`Icons.cs`) avec leurs images de référence C#.

## Phase 3 — notes

- Icônes : la règle de placement de WPF (`Stretch.Uniform` d'un `Path`) a été mesurée contre la référence : le tracé
  remplit le carré moins l'épaisseur du trait, centré. Direct2D ignore les figures « creuses » dans le calcul des bornes :
  les figures sont déclarées pleines (sans effet sur le trait).
- Texte et traits fins : faits uniquement de bords, leur écart brut est dominé par l'anticrénelage (WPF rastérise les glyphes
  et les traits avec son propre code). Critère propre à ces éléments : écart moyen < 2/255 et moins de 5 % de pixels
  au-delà de 8/255 **après un lissage 3×3** (`compare::diff_smoothed`), plus un contrôle à l'œil sur les planches
  agrandies `target/parity/*.comparaison.png` (exemple `comparer`) : formes, positions, épaisseurs et soulignement identiques.
  Résultats bruts : icônes moyen 1,1-1,2/255 (max 44) ; texte moyen 0,13-1,45/255, max 255 sur quelques pixels du gras italique.
  Les réglages DirectWrite par défaut sont les plus proches de WPF (18 combinaisons gamma/contraste/mode essayées).

- Images de référence : `tests/Hub.Tests/RenderReferenceTests.cs` rend hors écran, avec le vrai code WPF, un faux bureau
  (aucune donnée personnelle) puis chaque élément ; `crates/hub-render/tests/parity.rs` rend les mêmes scènes en Rust
  et les compare pixel par pixel (écart max, écart moyen, part des pixels qui s'écartent de plus de 8/255).
  Rendus Rust et cartes des écarts : `target/parity/`. Régénérer les références : `HUB_WRITE_REFERENCE=1 dotnet test --filter RenderReference`.
- Seuil de validation : écart moyen < 2/255 et moins de 2 % de pixels au-delà de 8/255. Les seuls écarts visibles à ×8
  sont l'anticrénelage du contour arrondi (1 pixel de large) : différence de rastériseur WPF / Direct2D.
- Mesuré : le `BlurEffect` WPF correspond à un flou gaussien d'écart type = rayon / 3 (test `flou_calibre_sur_wpf`).
- WPF mélange les dégradés en alpha non prémultiplié (un dégradé vers `Transparent` éclaircit) ; Direct2D en prémultiplié :
  des arrêts intermédiaires calculés comme WPF reproduisent le résultat.
- Vérifié aussi sur la vraie carte graphique (pas seulement WARP) : écart moyen ≤ 0,14/255.
- Réfraction : même calcul processeur que le C# (une fois par carte et par ouverture). Passage en shader GPU possible
  plus tard si les mesures le justifient.

## Phase 2 — notes (terminée)

Anciennes consignes de la phase 3 :
1. Lire en entier `Windows/GlassTheme.cs`, `GlassBackdrop.cs`, `GlassRefraction.cs`, `LiquidGlassSurface.cs`, `GlassProgressBar.cs`,
   `GlassMotion.cs`, `HubMotion.cs`, `Themes/Dark.xaml` et la partie dessin de `HubWindow.cs`/`WidgetHost.cs`.
2. Avant de dessiner quoi que ce soit en Rust : **captures de référence de la version C#** (hub ouvert, chaque widget,
   chaque boîte de dialogue, 100 % et 125 %), contenus figés, enregistrées dans `docs/reference/` (sans données personnelles).
   Mesurer aussi le hub ouvert (mémoire, processeur, GPU, temps d'ouverture).
3. Créer `crates/hub-render` : fenêtre plein écran sans bordure par écran, D3D11 + D2D 1.1 + DirectComposition,
   DirectWrite (Segoe UI Variable), capture d'écran (BitBlt comme le C#, puis Desktop Duplication si plus rapide),
   flou gaussien (effet D2D, même rayon que `BlurEffect`), verre et réfraction (effet D2D personnalisé, même calcul que `GlassPixels`),
   ombres (effet D2D `Shadow`), courbes d'animation identiques à `HubMotion`/`GlassMotion`.
4. Outil de comparaison d'images (écart par pixel, seuil « invisible à l'œil ») pour valider chaque élément contre la référence.

## Phase 2 — notes (terminée)

1. `crates/hub-sys` (fait) :
   - instance unique `Local\Hub.SingleInstance` (même nom que le C# : les deux versions ne peuvent pas tourner ensemble) ;
   - démarrage automatique (HKCU `Run`, valeur `Hub` = `"chemin"`), désinstallation (port de `Uninstaller.cs`
     et de son test `CleanupCommand`) ;
   - notifications Windows (AUMID `Hub.Desktop`, port de `Toasts.cs` et `ToastTests`) ;
   - raccourci global (port de `TaskbarButton.ParseHotkey` + `HotkeyTests`, `IsFullscreen`) ;
   - crochet souris bas niveau (port de `MouseHook.cs` + `MouseHookTests`).
2. Mise à jour (port de `Updater.cs`) avec WinHTTP : vérification, téléchargement, SHA-256, `Hub.exe` → `Hub.exe.old`,
   lancement avec `--updated`, attente du mutex 15 s, nettoyage ; port de `UpdaterLiveTests`.
   **Compatibilité C# → Rust** : la version C# 1.0.x télécharge l'asset `Hub.exe`, vérifie `Hub.exe.sha256`,
   puis lance le nouveau fichier avec `--updated`. Le Hub.exe Rust doit donc : garder ce nom, accepter `--updated`,
   attendre la fermeture de l'ancien (mutex) et supprimer `Hub.exe.old`. Rien d'autre n'est nécessaire côté C#.
   **Retour arrière** (fait, `rollback.rs`) : après une mise à jour, `Hub.exe.old` est gardé et chaque démarrage est compté
   dans `Hub.exe.essai`. 60 s de fonctionnement normal valident la nouvelle version (l'ancienne est alors effacée).
   Plus de 3 démarrages sans validation, ou une panique pendant l'essai : la nouvelle est mise de côté (`Hub.exe.echec`),
   l'ancienne est remise et relancée. Fonctionne aussi pour le passage C# → Rust (la version C# laisse `Hub.exe.old`).
   Limite connue : après un retour à la version C#, celle-ci reproposera la mise à jour Rust le lendemain.

---

## 8. Validation avant publication (aucune publication tant qu'une case est vide)

- [ ] Toutes les fonctionnalités de la version C# présentes (inventaire §3 entièrement ✅)
- [ ] Parité visuelle : captures de référence C# vs Rust, mêmes écrans / DPI / contenus figés, différences invisibles à l'œil
- [ ] Profil d'un vrai utilisateur repris sans rien reconfigurer (y compris comptes et secrets)
- [ ] Mise à jour réelle 1.0.x C# → Rust, puis retour arrière
- [ ] Windows 10 et Windows 11
- [ ] Mesures avant/après réelles (§6), aucune régression de fluidité ni de temps d'ouverture
- [ ] Tous les tests C# portés + nouveaux tests ; `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, `cargo build --release`, `cargo audit`
- [ ] Tests d'utilisation prolongée (fuites mémoire)

---

## 9. Résultats des tests

| Date | Commande | Résultat |
|---|---|---|
| 2026-12-15 | `cargo test` (hub-core) | 70 réussis, 0 échec |
| 2026-12-15 | `cargo clippy --all-targets -- -D warnings` | aucun avertissement |
| 2026-12-15 | `cargo fmt --check` | OK |
| 2026-12-15 | `cargo audit` (40 dépendances) | aucune vulnérabilité connue |
| 2026-12-15 | `dotnet test --filter RustCompat` | 2 réussis : la fixture est la sortie exacte du C#, et le C# relit un profil écrit par Rust sans perte |
| 2026-12-15 | `cargo test` (hub-core + hub-sys) | 89 réussis, 0 échec |
| 2026-12-15 | `HUB_LIVE_UPDATE=1 cargo test -p hub-sys --test live_update` | 3 réussis : 1.0.3 proposée à une 1.0.1/1.0.2, vrai téléchargement de 78 Mo vérifié et installé (fichier test), fichier altéré refusé sans rien changer |
| 2026-12-15 | `cargo clippy --all-targets -D warnings`, `cargo fmt --check`, `cargo audit` (53 dépendances) | OK, aucune vulnérabilité |
| 2026-12-15 | `cargo test` (hub-core + hub-sys + hub-render) | 103 réussis, 0 échec |
| 2026-12-15 | `cargo test -p hub-render --test parity -- --nocapture` | parité WPF : verre dépoli max 2/255 ; 6 cartes moyen ≤ 0,18/255 (≤ 0,33 % de pixels > 8/255) ; progression ≤ 0,02/255 ; fond max 3/255 ; idem sur carte graphique |
| 2026-12-15 | `dotnet test` | 366 réussis |
| 2026-12-15 | `cargo test` + parité icônes et texte | 108 réussis ; 30 icônes (24 et 16 px) et 7 textes conformes au critère des traits fins |
| 2026-12-15 | `cargo test` | 112 réussis (dont catalogue et cartes sans verre) |
| 2026-12-15 | `Hub.exe --essai` lancé 13 s puis arrêté | démarre, reste en attente : 1,7 Mo privés ; 78 ms de processeur en 10 s (souris bougée pendant la mesure ? à remesurer sans toucher) |
| 2026-12-15 | `cargo test` + parité mode édition | 113 réussis ; contour, croix, poignée, barre conformes au critère des traits fins |
| 2026-12-15 | `examples/vitrine.rs` à l'écran, 3 ouvertures | fonctionne : animation fluide, 0 % de processeur immobile ; mesures en §6 |

Non exécutés (volontairement, ils modifieraient le PC réel) : écriture du démarrage auto dans le vrai registre,
désinstallation réelle, affichage d'une vraie notification, rejeu d'un clic. Ils seront vérifiés avec l'exécutable complet (phase 4).

Tests C# portés en phase 1 : GeometryTests, SnappingTests (+ WidgetShape), LayoutStoreTests, LayoutTemplatesTests,
MotionMathTests, GestureRecognizerTests, GestureSurfaceTests, UpdateInfoTests, ScreenTests (partie calcul),
FixTests (partie profil), OptionsNumberTests, TextStyleTests (résolution et chargement), ReviewFixTests, SnapshotTests,
LayoutOpsTests. Phase 2 : HotkeyTests, MouseHookTests, ToastTests (XML), UpdaterLiveTests, FixTests (raccourci, plein écran),
AutoStartTests, UninstallerTests. Restent ceux liés à l'interface et aux widgets (phases 3 à 5).

---

## 10. Problèmes rencontrés et décisions

| Date | Sujet | Décision |
|---|---|---|
| 2026-12-15 | Chaîne GNU : `dlltool` fourni par rustup ne trouve pas l'assembleur | passage à MSVC (Build Tools 2022 installés) |
| 2026-12-15 | `System.Text.Json` refuse beaucoup de cas que `serde` accepte | lecture Rust volontairement plus tolérante, jamais l'inverse ; listé en §5 |
| 2026-12-15 | L'historique annuler/rétablir C# gardait des références d'objets | instantanés par copie identifiés par `Id` ; même comportement, testé |
| 2026-12-15 | Où faire la migration | dans la copie « amis » (`hub-app`), comme demandé ; la version personnelle (`H3hsyx/Hub`) recevra la même migration une fois validée (règle « toujours les deux versions ») |

| 2026-12-15 | `windows` 0.101 est la dernière version, son API a beaucoup changé | `windows-sys` 0.59 pour Win32 et `windows` 0.61 pour WinRT, versions stables et bien connues ; montée de version à évaluer plus tard |
| 2026-12-15 | Un mutex Windows appartient au fil qui l'a créé | `SingleInstance` n'est pas `Send` : créé et libéré sur le fil principal |
| 2026-12-15 | Version minimale de Rust | 1.85 (fonctions `is_none_or` utilisées) ; compilé avec 1.100 |

| 2026-12-15 | Comment valider « identique à l'œil » | références rendues par le vrai code WPF hors écran, comparaison automatique ; WARP pour des tests reproductibles + passe sur la vraie carte graphique |

| 2026-12-15 | Mesurer sans gêner l'utilisateur | le script de mesure envoie des touches et prend l'écran : c'est l'utilisateur qui le lance quand il n'utilise pas le PC |
| 2026-12-15 | Appareil graphique hub fermé | rendu 30 s après la fermeture (réouverture rapide entre-temps) : 90 Mo de pilote qui ne restent pas en permanence |

## 11. Commandes utiles

```powershell
cargo fmt --check; cargo clippy --all-targets -- -D warnings; cargo test
dotnet test tests/Hub.Tests                       # tests C# (dont compatibilité avec les fichiers Rust)
$env:HUB_WRITE_GOLDEN=1; cargo test --test profile  # régénérer la fixture « écrite par Rust »
$env:HUB_LIVE_UPDATE=1; cargo test -p hub-sys --test live_update -- --nocapture  # vraie mise à jour depuis GitHub
cargo run --release -p hub-render --example vitrine   # démonstration à l'écran (Win+Alt+J), affiche ses mesures
```
