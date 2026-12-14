using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Shapes;

namespace Hub.Windows;

internal static class GlassMotion
{
    public static void Press(FrameworkElement element, bool pressed, bool enabled)
    {
        if (element.RenderTransform is not ScaleTransform scale)
        {
            if (!enabled || !pressed) return;
            element.RenderTransformOrigin = new Point(0.5, 0.5);
            element.RenderTransform = scale = new ScaleTransform();
        }
        var targetX = pressed && enabled ? (element is Button ? 0.94 : 0.987) : 1;
        var targetY = pressed && enabled ? (element is Button ? 0.94 : 0.965) : 1;
        var fromX = scale.ScaleX;
        var fromY = scale.ScaleY;
        scale.ScaleX = targetX;
        scale.ScaleY = targetY;
        if (!enabled || !Hub.Windows.GlassTheme.Animations)
        {
            scale.BeginAnimation(ScaleTransform.ScaleXProperty, null);
            scale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
            return;
        }
        DoubleAnimation Animate(double from, double to) => new(from, to, TimeSpan.FromMilliseconds(pressed ? 85 : 390))
        {
            EasingFunction = pressed ? new QuadraticEase() : new ElasticEase { Oscillations = 1, Springiness = 5, EasingMode = EasingMode.EaseOut },
            FillBehavior = FillBehavior.Stop,
        };
        scale.BeginAnimation(ScaleTransform.ScaleXProperty, Animate(fromX, targetX));
        scale.BeginAnimation(ScaleTransform.ScaleYProperty, Animate(fromY, targetY));
    }

    public static void Fade(UIElement element, double target, bool animate)
    {
        animate &= Hub.Windows.GlassTheme.Animations;
        if (animate && (double)element.GetAnimationBaseValue(UIElement.OpacityProperty) == target) return;
        var from = element.Opacity;
        element.Opacity = target;
        element.BeginAnimation(UIElement.OpacityProperty, animate && from != target
            ? new DoubleAnimation(from, target, TimeSpan.FromMilliseconds(210))
              { EasingFunction = new QuadraticEase { EasingMode = EasingMode.EaseOut }, FillBehavior = FillBehavior.Stop }
            : null);
    }

    public static Button Button(string icon, string label, Action click, bool primary, Func<bool> effectsEnabled)
    {
        var root = new FrameworkElementFactory(typeof(Grid));
        root.SetValue(Panel.BackgroundProperty, Brushes.Transparent);
        var surface = new FrameworkElementFactory(typeof(Border));
        surface.Name = "glass";
        surface.SetValue(Border.CornerRadiusProperty, new CornerRadius(30));
        surface.SetValue(Border.BackgroundProperty, ButtonGlass(primary, highlighted: false));
        surface.SetValue(Border.BorderBrushProperty, new LinearGradientBrush(new GradientStopCollection
        {
            new(Color.FromArgb(150, 255, 255, 255), 0), new(Color.FromArgb(30, 255, 255, 255), 0.28),
            new(Color.FromArgb(3, 255, 255, 255), 0.58), new(Color.FromArgb(103, 255, 255, 255), 1),
        }, new Point(0.1, 0), new Point(0.9, 1)));
        surface.SetValue(Border.BorderThicknessProperty, new Thickness(1));
        root.AppendChild(surface);
        var shine = new FrameworkElementFactory(typeof(Border));
        shine.SetValue(Border.CornerRadiusProperty, new CornerRadius(30));
        shine.SetValue(FrameworkElement.MarginProperty, new Thickness(1.7));
        shine.SetValue(Border.BackgroundProperty, new RadialGradientBrush(
            Color.FromArgb(primary ? (byte)36 : (byte)20, 255, 255, 255), Colors.Transparent)
        {
            Center = new Point(0.27, 0.10), GradientOrigin = new Point(0.27, 0.10), RadiusX = 0.8, RadiusY = 0.55,
        });
        root.AppendChild(shine);
        var content = new FrameworkElementFactory(typeof(ContentPresenter));
        content.SetValue(FrameworkElement.HorizontalAlignmentProperty, HorizontalAlignment.Center);
        content.SetValue(FrameworkElement.VerticalAlignmentProperty, VerticalAlignment.Center);
        root.AppendChild(content);
        var template = new ControlTemplate(typeof(Button)) { VisualTree = root };
        foreach (var property in new[] { UIElement.IsMouseOverProperty, UIElement.IsKeyboardFocusedProperty })
        {
            var hover = new Trigger { Property = property, Value = true };
            hover.Setters.Add(new Setter(Border.BackgroundProperty, ButtonGlass(primary, highlighted: true), "glass"));
            template.Triggers.Add(hover);
        }
        var button = new Button
        {
            Template = template, ToolTip = label, Width = primary ? 44 : 36, Height = primary ? 44 : 36,
            Margin = new Thickness(primary ? 7 : 3, 0, primary ? 7 : 3, 0), Cursor = Cursors.Hand, Foreground = Brushes.White,
            VerticalAlignment = VerticalAlignment.Center,
        };
        if (primary) PlaybackIcon(button, false);
        else button.Content = Hub.Widgets.Icons.Shape(icon, 19);
        System.Windows.Automation.AutomationProperties.SetName(button, label);
        button.PreviewMouseLeftButtonDown += (_, _) => Press(button, true, effectsEnabled());
        button.PreviewMouseLeftButtonUp += (_, _) => Press(button, false, effectsEnabled());
        button.LostMouseCapture += (_, _) => Press(button, false, effectsEnabled());
        button.Click += (_, _) => click();
        return button;
    }

    public static void PlaybackIcon(Button button, bool playing)
    {
        button.Content = new Path
        {
            Data = Geometry.Parse(playing
                ? "M6,5 Q6,4 7,4 H9 Q10,4 10,5 V19 Q10,20 9,20 H7 Q6,20 6,19 Z M14,5 Q14,4 15,4 H17 Q18,4 18,5 V19 Q18,20 17,20 H15 Q14,20 14,19 Z"
                : "M8,4 Q7,3.5 7,5 V19 Q7,20.5 8,20 L20,13 Q21.5,12 20,11 Z"),
            Fill = Brushes.White, Width = 24, Height = 24, Stretch = Stretch.None,
            SnapsToDevicePixels = true, IsHitTestVisible = false,
        };
        System.Windows.Automation.AutomationProperties.SetName(button, playing ? "Pause" : "Lecture");
    }

    private static Brush ButtonGlass(bool primary, bool highlighted) =>
        new LinearGradientBrush(new GradientStopCollection
        {
            new(Color.FromArgb(highlighted ? (byte)103 : primary ? (byte)67 : (byte)35, 249, 253, 255), 0),
            new(Color.FromArgb(highlighted ? (byte)54 : primary ? (byte)34 : (byte)18, 220, 237, 251), 0.48),
            new(Color.FromArgb(14, 14, 24, 40), 0.76),
            new(Color.FromArgb(primary ? (byte)41 : (byte)26, 245, 251, 255), 1),
        }, new Point(0.22, 0), new Point(0.68, 1));
}
