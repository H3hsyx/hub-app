using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Animation;

namespace Hub.Windows;

/// <summary>
/// Animations communes du hub : courtes, interruptibles (chaque nouvelle animation reprend de la valeur affichee),
/// aucune ne tourne en continu, et toutes se coupent avec « Reduire les animations » ou la preference Windows.
/// </summary>
public static class HubMotion
{
    private static readonly IEasingFunction Out = new CubicEase { EasingMode = EasingMode.EaseOut };

    private static DoubleAnimation To(double to, double ms, double delayMs = 0) =>
        new(to, TimeSpan.FromMilliseconds(ms)) { EasingFunction = Out, BeginTime = TimeSpan.FromMilliseconds(delayMs) };

    private static DoubleAnimation FromTo(double from, double to, double ms, double delayMs = 0) =>
        new(from, to, TimeSpan.FromMilliseconds(ms)) { EasingFunction = Out, BeginTime = TimeSpan.FromMilliseconds(delayMs), FillBehavior = FillBehavior.Stop };

    /// <summary>Apparition : la carte monte de quelques pixels et grossit a peine en apparaissant.</summary>
    public static void Appear(WidgetHost host, double delayMs)
    {
        if (!GlassTheme.Animations) return;
        // transparente pendant son delai puis fondu, dans une seule animation : l'opacite de base reste 1,
        // une animation interrompue (hub cache aussitot) ne peut donc jamais laisser une carte invisible
        var fade = new DoubleAnimationUsingKeyFrames { FillBehavior = FillBehavior.Stop };
        fade.KeyFrames.Add(new DiscreteDoubleKeyFrame(0, KeyTime.FromTimeSpan(TimeSpan.Zero)));
        fade.KeyFrames.Add(new DiscreteDoubleKeyFrame(0, KeyTime.FromTimeSpan(TimeSpan.FromMilliseconds(delayMs))));
        fade.KeyFrames.Add(new EasingDoubleKeyFrame(1, KeyTime.FromTimeSpan(TimeSpan.FromMilliseconds(delayMs + 300)), Out));
        host.BeginAnimation(UIElement.OpacityProperty, fade);
        host.MotionOffset.BeginAnimation(TranslateTransform.YProperty, FromTo(14, 0, 380, delayMs));
        host.MotionScale.BeginAnimation(ScaleTransform.ScaleXProperty, FromTo(0.96, Base(host.MotionScale), 380, delayMs));
        host.MotionScale.BeginAnimation(ScaleTransform.ScaleYProperty, FromTo(0.96, Base(host.MotionScale), 380, delayMs));
    }

    /// <summary>Sortie : la carte retrecit et s'efface, puis <paramref name="done"/> la retire vraiment.</summary>
    public static void Disappear(WidgetHost host, Action done)
    {
        if (!GlassTheme.Animations) { done(); return; }
        host.IsHitTestVisible = false;
        var fade = FromTo(1, 0, 170);
        fade.FillBehavior = FillBehavior.HoldEnd;
        fade.Completed += (_, _) => done();
        host.MotionScale.BeginAnimation(ScaleTransform.ScaleXProperty, To(0.92, 170));
        host.MotionScale.BeginAnimation(ScaleTransform.ScaleYProperty, To(0.92, 170));
        host.BeginAnimation(UIElement.OpacityProperty, fade);
    }

    /// <summary>
    /// Glissement : apres un annuler, un modele ou un retour dans l'ecran, la carte part de son ancienne place
    /// au lieu de sauter (seul un decalage visuel est anime : la position reelle est deja la nouvelle).
    /// </summary>
    public static void GlideFrom(WidgetHost host, Point oldTopLeft, Point newTopLeft)
    {
        if (!GlassTheme.Animations) return;
        var dx = oldTopLeft.X - newTopLeft.X;
        var dy = oldTopLeft.Y - newTopLeft.Y;
        if (Math.Abs(dx) < 1 && Math.Abs(dy) < 1) return;
        host.MotionOffset.BeginAnimation(TranslateTransform.XProperty, FromTo(dx, 0, 420));
        host.MotionOffset.BeginAnimation(TranslateTransform.YProperty, FromTo(dy, 0, 420));
    }

    /// <summary>Entree en mode edition : les cartes reculent a peine (on voit qu'elles sont « detachees ») ; retour a la sortie.</summary>
    public static void EditScale(WidgetHost host, bool editing)
    {
        var target = editing ? 0.975 : 1;
        if (!GlassTheme.Animations)
        {
            host.MotionScale.BeginAnimation(ScaleTransform.ScaleXProperty, null);
            host.MotionScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
            host.MotionScale.ScaleX = host.MotionScale.ScaleY = target;
            return;
        }
        host.MotionScale.ScaleX = host.MotionScale.ScaleY = target; // valeur de base : les autres animations y reviennent
        host.MotionScale.BeginAnimation(ScaleTransform.ScaleXProperty, To(target, 240));
        host.MotionScale.BeginAnimation(ScaleTransform.ScaleYProperty, To(target, 240));
    }

    /// <summary>Parallaxe : applique directement (suivi de la souris, pas d'animation qui tourne).</summary>
    public static void SetParallax(WidgetHost host, Vector offset)
    {
        host.ParallaxOffset.X = offset.X;
        host.ParallaxOffset.Y = offset.Y;
    }

    private static double Base(ScaleTransform s) => (double)s.GetAnimationBaseValue(ScaleTransform.ScaleXProperty);
}
