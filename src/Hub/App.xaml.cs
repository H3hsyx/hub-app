using System.Windows;
using Hub.Core;
using Hub.Gestures;
using Hub.Interop;
using Hub.Widgets;
using Hub.Windows;

namespace Hub;

public partial class App : Application
{
    private Mutex? _single;
    private GestureController? _gesture;

    protected override void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);
        var first = false;
        // apres une mise a jour, l'ancien hub est en train de se fermer : on attend qu'il libere sa place (15 s au plus)
        var tries = e.Args.Contains(Updater.UpdatedArgument) ? 30 : 1;
        for (var i = 0; i < tries && !first; i++)
        {
            _single?.Dispose();
            _single = new Mutex(true, @"Local\Hub.SingleInstance", out first);
            if (!first && i + 1 < tries) Thread.Sleep(500);
        }
        if (!first) { Shutdown(); return; } // deja lance : pas de deuxieme bouton
        if (e.Args.Contains(Updater.UpdatedArgument)) Updater.CleanupOldVersion();

        var registry = new WidgetRegistry();
        foreach (var type in WidgetCatalog.All) registry.Register(type);
        Toasts.Register(); // identifiant pour les vraies notifications Windows (minuteur)

        var hub = new HubWindow(new LayoutStore(LayoutStore.DefaultPath), registry);
        // une erreur imprevue ne doit pas tuer l'app residente (et son bouton) : on la note et on ferme le hub
        DispatcherUnhandledException += (_, ev) =>
        {
            LogError(ev.Exception);
            ev.Handled = true;
            try { hub.CloseHub(); } catch (Exception) { }
        };
        hub.OpenedChanged += () =>
        {
            if (hub.IsOpen) return;
            // hub ferme : on rend la memoire au systeme, une fois que WPF a lache la capture floutee
            Dispatcher.BeginInvoke(() =>
            {
                GC.Collect();
                GC.WaitForPendingFinalizers();
                GC.Collect();
                Native.TrimWorkingSet();
            }, System.Windows.Threading.DispatcherPriority.ApplicationIdle);
        };
        var button = new TaskbarButton(hub);
        // fenetre creee meme cachee : c'est elle qui recoit le raccourci Win+Alt+H
        new System.Windows.Interop.WindowInteropHelper(button).EnsureHandle();
        if (hub.Settings.ShowTaskbarButton) button.Show();
        if (!hub.Settings.FirstRunDone)
        {
            // version en un seul .exe : pas d'installeur, c'est le premier lancement qui l'inscrit au demarrage
            AutoStart.Set(true);
            hub.Settings.FirstRunDone = true;
            hub.SaveSettings();
            Dispatcher.BeginInvoke(() => MessageBox.Show(
                "Hub est lancé et démarrera avec Windows.\n\n" +
                "Pour l'ouvrir : Win+Alt+H, ou maintiens le clic droit sur le bureau et glisse vite à gauche puis à droite. " +
                "(Un bouton dans la barre des tâches peut être ajouté dans les réglages.)\n\n" +
                "Ensuite : + pour ajouter des widgets, clic droit sur un widget pour ses réglages. " +
                "Le démarrage automatique se coupe dans les réglages du hub.",
                "Bienvenue dans Hub", MessageBoxButton.OK, MessageBoxImage.Information), System.Windows.Threading.DispatcherPriority.ApplicationIdle);
        }
        _gesture = new GestureController(hub);
        StartUpdateChecks(hub);
        // apres le demarrage aussi : sinon ~110 Mo jusqu'a la premiere fermeture du hub
        Dispatcher.BeginInvoke(Native.TrimWorkingSet, System.Windows.Threading.DispatcherPriority.ApplicationIdle);
    }

    /// <summary>
    /// Une minute apres le demarrage puis une fois par jour : si une nouvelle version existe, on propose de l'installer.
    /// La question attend que le hub soit ferme (pas de fenetre par-dessus ce qu'on fait dans le hub).
    /// </summary>
    private void StartUpdateChecks(HubWindow hub)
    {
        var timer = new System.Windows.Threading.DispatcherTimer { Interval = TimeSpan.FromMinutes(1) };
        var busy = false;
        timer.Tick += async (_, _) =>
        {
            if (busy || !hub.Settings.AutoUpdate) { timer.Interval = TimeSpan.FromHours(24); return; }
            if (hub.IsOpen) { timer.Interval = TimeSpan.FromMinutes(10); return; }
            busy = true;
            timer.Interval = TimeSpan.FromHours(24);
            try
            {
                if (await Updater.CheckAsync() is not { } info) return;
                var notes = info.Notes.Length > 600 ? info.Notes[..600] + "…" : info.Notes;
                var answer = MessageBox.Show(
                    $"Une nouvelle version de Hub est disponible : {info.Version.ToString(3)} (tu as la {Updater.Current.ToString(3)}).\n\n" +
                    (notes.Length > 0 ? "Nouveautés :\n" + notes + "\n\n" : "") + "Mettre à jour maintenant ? Le hub redémarrera tout seul.",
                    "Mise à jour de Hub", MessageBoxButton.YesNo, MessageBoxImage.Information);
                if (answer != MessageBoxResult.Yes) return; // redemande demain
                var (ok, error) = await Updater.InstallAsync(info);
                if (ok) { Shutdown(); return; } // le nouveau hub prend le relais
                MessageBox.Show(error, "Mise à jour de Hub", MessageBoxButton.OK, MessageBoxImage.Warning);
            }
            finally { busy = false; }
        };
        timer.Start();
    }

    private static void LogError(Exception ex)
    {
        try
        {
            var path = System.IO.Path.Combine(System.IO.Path.GetDirectoryName(LayoutStore.DefaultPath)!, "erreurs.log");
            System.IO.Directory.CreateDirectory(System.IO.Path.GetDirectoryName(path)!);
            System.IO.File.AppendAllText(path, $"{DateTime.Now:s} {ex}\n\n");
        }
        catch (Exception) { } // le journal ne doit jamais provoquer une nouvelle erreur
    }

    protected override void OnExit(ExitEventArgs e)
    {
        _gesture?.Dispose(); // retire le hook souris
        try { _single?.ReleaseMutex(); } catch (Exception) { } // libere tout de suite la place pour le hub mis a jour
        _single?.Dispose();
        base.OnExit(e);
    }
}
