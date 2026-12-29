//! Aperçus hors écran des fenêtres de réglages.
use hub_core::{text_style::resolve, WidgetStyle};
use hub_render::{
    forms::{self, Form, TextTab},
    image::save_png,
    settings,
    spotify::PARTS,
    Gpu,
};
fn main() -> windows::core::Result<()> {
    let gpu = Gpu::new(true)?;
    let out = std::path::Path::new("target/verre");
    std::fs::create_dir_all(out).ok();
    let logos = gpu.render(544, 136, |dc| {
        // SAFETY: fond de démonstration pendant BeginDraw.
        unsafe {
            dc.Clear(Some(&windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F { r: 0.14, g: 0.16, b: 0.19, a: 1. }));
        }
        for (i, t) in hub_core::catalog::ALL.iter().enumerate() {
            let x = 16. + 60. * (i % 9) as f64;
            let y = 20. + 64. * (i / 9) as f64;
            hub_render::brands::widget_icon(&gpu, t.name, t.icon, x, y, 32., hub_core::color::Color::WHITE)?;
        }
        Ok(())
    })?;
    save_png(&logos, &out.join("Hub-Logos.png"))?;
    let render = |name: &str, f: Form| -> windows::core::Result<()> {
        let (size, _) = f.window_layout()?;
        let image = gpu.render(size.width.ceil() as u32, size.height.ceil() as u32, |dc| {
            // SAFETY: fond de démonstration pendant BeginDraw.
            unsafe {
                dc.Clear(Some(&windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F { r: 0.1, g: 0.11, b: 0.12, a: 1. }));
            }
            f.draw_window(&gpu, &Default::default(), false, &mut |_, _, _| Ok(())).map(|_| ())
        })?;
        save_png(&image, &out.join(format!("Hub-{name}.png")))
    };
    let labels: Vec<_> = PARTS.iter().map(|p| p.label).collect();
    let index = labels.iter().position(|&s| s == "Titre").unwrap_or(0);
    let plain = resolve(&PARTS[index].defaults, None);
    for (i, name) in ["Carte", "Apparence", "General", "Connexion"].iter().enumerate() {
        let t = TextTab { parts: &labels, part: index, relative: false, fonts: &["(Par défaut)"], font: 0, r: &plain };
        let opts = forms::spotify_account_options(2, false, "", "Compte non connecté.", true, false);
        render(name, settings::widget("Spotify", &WidgetStyle::default(), Some(t), Some(opts), i))?;
    }
    render(
        "Twitch",
        settings::widget("Twitch", &Default::default(), None, Some(forms::twitch_options("", "", "", &["Par défaut"], 0)), 1),
    )?;
    for (name, f) in ["GeneralHub", "Effets", "Confidentialite", "Guide"].into_iter().zip(settings::hub_pages(
        &Default::default(),
        false,
        env!("CARGO_PKG_VERSION"),
        Some("Win+Alt+J"),
    )) {
        render(name, f)?;
    }
    render(
        "YouTube",
        settings::widget(
            "YouTube",
            &Default::default(),
            None,
            Some(forms::youtube_options("", 0, false, "5".into(), &["Par défaut"], 0)),
            1,
        ),
    )
}
