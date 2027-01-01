//! Draws the app's icon, an amber page with its corner turned down, into `web/public/`:
//! `cargo run -p dogear-core --example make_icons`.

use agg_gui::{Color, Framebuffer, GfxCtx};
use dogear_core::theme;

fn main() -> std::io::Result<()> {
    for size in [192u32, 512] {
        let s = f64::from(size);
        let mut fb = Framebuffer::new(size, size);
        let mut ctx = GfxCtx::new(&mut fb);
        ctx.clear(Color::from_rgb8(16, 17, 19));
        // Inside the middle 80%, which is all a phone's mask is sure to keep.
        let (left, right, low, high) = (s * 0.25, s * 0.75, s * 0.2, s * 0.8);
        let fold = s * 0.17;
        ctx.set_fill_color(theme::GOLD);
        ctx.begin_path();
        ctx.move_to(left, low);
        ctx.line_to(right, low);
        ctx.line_to(right, high - fold);
        ctx.line_to(right - fold, high);
        ctx.line_to(left, high);
        ctx.close_path();
        ctx.fill();
        ctx.set_fill_color(theme::GOLD.lerp(Color::white(), 0.6));
        ctx.begin_path();
        ctx.move_to(right - fold, high);
        ctx.line_to(right, high - fold);
        ctx.line_to(right - fold, high - fold);
        ctx.close_path();
        ctx.fill();
        ctx.set_fill_color(theme::ON_ACCENT);
        ctx.begin_path();
        ctx.move_to(s * 0.42, s * 0.31);
        ctx.line_to(s * 0.42, s * 0.56);
        ctx.line_to(s * 0.63, s * 0.435);
        ctx.close_path();
        ctx.fill();
        drop(ctx);
        let png = agg_gui::encode_png_rgba_at_density(&fb.pixels_flipped(), size, size, 1)
            .map_err(std::io::Error::other)?;
        let path = format!(
            "{}/../web/public/icon-{size}.png",
            env!("CARGO_MANIFEST_DIR")
        );
        std::fs::write(path, png)?;
    }
    Ok(())
}
