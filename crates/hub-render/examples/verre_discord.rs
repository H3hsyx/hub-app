use hub_core::{discord::parse, primitives::rect};
use hub_render::{
    discord::{draw, View},
    image::save_png,
    Gpu,
};
mod common;
fn main() -> windows::core::Result<()> {
    let gpu = Gpu::new(true)?;
    let data=parse(br#"{"id":"123456789012345678","name":"Le salon","presence_count":12,"members":[{"username":"Max","channel_id":"223456789012345678"},{"username":"Luna","channel_id":"223456789012345678"},{"username":"Noah"},{"username":"Alex"}],"channels":[{"name":"Gaming","id":"223456789012345678"},{"name":"Musique","id":"323456789012345678"},{"name":"Discussion","id":"423456789012345678"}]}"#,"123456789012345678","Luna").unwrap();
    common::board(&gpu, "discord", |g, c, _| {
        draw(g, c, View { guild: Some(&data), status: "", muted: Some(false), hover: None, offset: 0 }).map(|_| ())
    })?;
    let img = gpu.render(420, 310, |dc| {
        // SAFETY: contexte ouvert pour le rendu de démonstration.
        unsafe {
            dc.Clear(Some(&windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F { r: 0.11, g: 0.10, b: 0.16, a: 1. }));
            dc.SetTransform(&windows_numerics::Matrix3x2::translation(20., 20.));
        }
        let hits =
            draw(&gpu, rect(0., 0., 380., 270.), View { guild: Some(&data), status: "", muted: Some(false), hover: Some(3), offset: 0 })?;
        assert_eq!(hits.len(), 5);
        Ok(())
    })?;
    std::fs::create_dir_all("target/verre").unwrap();
    save_png(&img, std::path::Path::new("target/verre/Hub-Discord.png"))
}
