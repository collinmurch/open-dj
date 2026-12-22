//! Draws GPUI scenes on the CPU, so screenshots need no GPU and match on every machine.
//! Anything it cannot draw is an error, never a silently wrong picture.

use anyhow::{Result, ensure};
use gpui::{
    AtlasKey, AtlasTextureId, AtlasTextureKind, AtlasTile, Bounds, DevicePixels, MonochromeSprite,
    PlatformAtlas, PlatformHeadlessRenderer, Point, PrimitiveBatch, Quad, Rgba, ScaledPixels,
    Scene, Size, TileId,
};
use image::RgbaImage;
use std::{
    borrow::Cow,
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

#[derive(Default)]
pub struct SoftwareRenderer {
    atlas: Arc<Atlas>,
}

impl PlatformHeadlessRenderer for SoftwareRenderer {
    fn render_scene_to_image(
        &mut self,
        scene: &Scene,
        size: Size<DevicePixels>,
    ) -> Result<RgbaImage> {
        let mut image = RgbaImage::from_pixel(
            size.width.0 as u32,
            size.height.0 as u32,
            image::Rgba([0, 0, 0, 255]),
        );
        let tiles = self.atlas.tiles();
        for batch in scene.batches() {
            match batch {
                PrimitiveBatch::Quads(range) => {
                    for quad in &scene.quads[range] {
                        draw_quad(&mut image, quad)?;
                    }
                }
                PrimitiveBatch::MonochromeSprites { range, .. } => {
                    for sprite in &scene.monochrome_sprites[range] {
                        draw_glyph(&mut image, sprite, &tiles.pixels[&sprite.tile.texture_id]);
                    }
                }
                other => anyhow::bail!("raster.rs cannot draw {other:?} yet"),
            }
        }
        Ok(image)
    }

    fn render_scene(&mut self, _: &Scene, _: Size<DevicePixels>) -> Result<()> {
        Ok(())
    }

    fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        self.atlas.clone()
    }
}

fn blend(image: &mut RgbaImage, x: u32, y: u32, color: Rgba, coverage: f32) {
    let alpha = color.a * coverage;
    let pixel = image.get_pixel_mut(x, y);
    for (channel, value) in [color.r, color.g, color.b].into_iter().enumerate() {
        let below = f32::from(pixel[channel]);
        pixel[channel] = (below + (value * 255.0 - below) * alpha).round() as u8;
    }
}

/// Pixels whose centres are inside both `bounds` and `mask`, as a graphics card would choose.
fn covered(
    image: &RgbaImage,
    bounds: Bounds<ScaledPixels>,
    mask: Bounds<ScaledPixels>,
) -> impl Iterator<Item = (u32, u32)> + use<> {
    let area = bounds.intersect(&mask);
    let clip = |edge: ScaledPixels, limit: u32| {
        (edge.as_f32() - 0.5).ceil().clamp(0.0, limit as f32) as u32
    };
    let rows = clip(area.top(), image.height())..clip(area.bottom(), image.height());
    let columns = clip(area.left(), image.width())..clip(area.right(), image.width());
    rows.flat_map(move |y| columns.clone().map(move |x| (x, y)))
}

fn draw_quad(image: &mut RgbaImage, quad: &Quad) -> Result<()> {
    let borders = quad.border_widths;
    let borders = [borders.top, borders.right, borders.bottom, borders.left];
    ensure!(
        borders.iter().all(|&width| width == ScaledPixels(0.0)),
        "raster.rs cannot draw borders yet"
    );
    let Some(fill) = quad.background.as_solid() else {
        anyhow::bail!("raster.rs cannot draw gradients or patterns yet");
    };
    let color = Rgba::from(fill);
    if color.a == 0.0 {
        return Ok(());
    }
    for (x, y) in covered(image, quad.bounds, quad.content_mask.bounds) {
        blend(image, x, y, color, corner_coverage(quad, x, y));
    }
    Ok(())
}

/// Below 1 only where a rounded corner cuts through a pixel.
fn corner_coverage(quad: &Quad, x: u32, y: u32) -> f32 {
    let bounds = quad.bounds;
    let center = bounds.center();
    let from_center = (
        x as f32 + 0.5 - center.x.as_f32(),
        y as f32 + 0.5 - center.y.as_f32(),
    );
    let corners = quad.corner_radii;
    let radius = match (from_center.0 < 0.0, from_center.1 < 0.0) {
        (true, true) => corners.top_left,
        (false, true) => corners.top_right,
        (true, false) => corners.bottom_left,
        (false, false) => corners.bottom_right,
    }
    .as_f32();
    let beyond = (
        from_center.0.abs() - bounds.size.width.as_f32() / 2.0 + radius,
        from_center.1.abs() - bounds.size.height.as_f32() / 2.0 + radius,
    );
    if radius > 0.0 && beyond.0 > 0.0 && beyond.1 > 0.0 {
        (0.5 + radius - beyond.0.hypot(beyond.1)).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

fn draw_glyph(image: &mut RgbaImage, sprite: &MonochromeSprite, coverage: &[u8]) {
    let color = Rgba::from(sprite.color);
    let size = sprite.tile.bounds.size;
    let origin = sprite
        .bounds
        .origin
        .map(|value| value.as_f32().round() as i64);
    for (x, y) in covered(image, sprite.bounds, sprite.content_mask.bounds) {
        let (column, row) = (i64::from(x) - origin.x, i64::from(y) - origin.y);
        if (0..i64::from(size.width.0)).contains(&column)
            && (0..i64::from(size.height.0)).contains(&row)
        {
            let index = (row * i64::from(size.width.0) + column) as usize;
            blend(image, x, y, color, f32::from(coverage[index]) / 255.0);
        }
    }
}

/// Gives every glyph its own texture.
#[derive(Default)]
struct Atlas(Mutex<Tiles>);

#[derive(Default)]
struct Tiles {
    by_key: HashMap<AtlasKey, AtlasTile>,
    pixels: HashMap<AtlasTextureId, Vec<u8>>,
    next: u32,
}

impl Atlas {
    fn tiles(&self) -> MutexGuard<'_, Tiles> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl PlatformAtlas for Atlas {
    fn get_or_insert_with<'a>(
        &self,
        key: AtlasKey,
        build: &mut dyn FnMut() -> Result<Option<(Size<DevicePixels>, Cow<'a, [u8]>)>>,
    ) -> Result<Option<AtlasTile>> {
        let mut tiles = self.tiles();
        if let Some(tile) = tiles.by_key.get(&key) {
            return Ok(Some(*tile));
        }
        ensure!(
            key.texture_kind() == AtlasTextureKind::Monochrome,
            "raster.rs cannot draw colour glyphs or images yet"
        );
        let Some((size, pixels)) = build()? else {
            return Ok(None);
        };
        tiles.next += 1;
        let texture_id = AtlasTextureId {
            index: tiles.next,
            kind: AtlasTextureKind::Monochrome,
        };
        let tile = AtlasTile {
            texture_id,
            tile_id: TileId(tiles.next),
            padding: 0,
            bounds: Bounds::new(Point::default(), size),
        };
        tiles.pixels.insert(texture_id, pixels.into_owned());
        tiles.by_key.insert(key, tile);
        Ok(Some(tile))
    }

    fn remove(&self, key: &AtlasKey) {
        self.remove_where(&mut |candidate| candidate == key);
    }

    fn remove_where(&self, predicate: &mut dyn FnMut(&AtlasKey) -> bool) {
        let Tiles { by_key, pixels, .. } = &mut *self.tiles();
        by_key.retain(|key, tile| {
            let keep = !predicate(key);
            if !keep {
                pixels.remove(&tile.texture_id);
            }
            keep
        });
    }

    fn texture_bytes(&self, texture_id: AtlasTextureId) -> usize {
        self.tiles().pixels.get(&texture_id).map_or(0, Vec::len)
    }

    fn take_glyphs_invalidated(&self) -> bool {
        false
    }
}
