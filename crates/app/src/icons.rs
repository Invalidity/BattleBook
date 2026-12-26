//! Aura icons drawn from the AQW game files already on the player's PC.
//!
//! Each aura message names its icon (`"icon":"i,i,i,i,i,LoO1"`): symbols in
//! the game client's SWF, which the Artix Game Launcher keeps in its cache
//! (`%APPDATA%\Artix Game Launcher\Cache`). BattleBook reads that cache,
//! draws the symbol's first frame and saves it as a PNG in its own folder
//! (`%LOCALAPPDATA%\BattleBook\icons`). Nothing from the game is bundled with
//! BattleBook or downloaded, and the cache is only read. When an icon can't
//! be found, the widgets keep their letter chip.
//!
//! The drawing covers what the icons use: shapes with solid and gradient
//! fills and lines, nested sprites with their matrices, colour transforms
//! and masks, and the first shape of a morph. Many icons animate, and their
//! first frame is often a flash that fades, so each animated sprite is drawn
//! at its middle frame. Bitmap fills, filters (glows, blurs) and blend modes
//! are left out, so a few icons look plainer than in the game.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use swf::{CharacterId, FillStyle, ShapeRecord, Tag};
use tiny_skia::{
    FillRule, GradientStop, LinearGradient, Mask, MaskType, Paint, PathBuilder, Pixmap,
    PixmapPaint, Point, RadialGradient, Shader, SpreadMode, Stroke, Transform,
};

/// Icons are drawn at this many pixels square, twice the chip size so they
/// stay sharp on high-DPI screens.
pub const ICON_PIXELS: u32 = 36;
/// Nested sprites deeper than this are left out.
const MAX_DEPTH: usize = 16;

/// The symbols to try for an aura's `icon` field, most specific first:
/// the game lists layers, and `i` is its empty placeholder.
pub fn icon_candidates(field: &str) -> Vec<&str> {
    field
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "i")
        .rev()
        .collect()
}

/// A colour transform: each channel times `mul`, plus `add` (0 to 255).
#[derive(Debug, Clone, Copy, PartialEq)]
struct ColorFx {
    mul: [f32; 4],
    add: [f32; 4],
}

impl ColorFx {
    const IDENTITY: Self = Self {
        mul: [1.0; 4],
        add: [0.0; 4],
    };

    fn from_swf(ct: &swf::ColorTransform) -> Self {
        Self {
            mul: [
                ct.r_multiply.to_f32(),
                ct.g_multiply.to_f32(),
                ct.b_multiply.to_f32(),
                ct.a_multiply.to_f32(),
            ],
            add: [
                f32::from(ct.r_add),
                f32::from(ct.g_add),
                f32::from(ct.b_add),
                f32::from(ct.a_add),
            ],
        }
    }

    /// This transform applied after `inner`.
    fn then(self, inner: Self) -> Self {
        let mut out = Self::IDENTITY;
        for i in 0..4 {
            out.mul[i] = self.mul[i] * inner.mul[i];
            out.add[i] = self.mul[i] * inner.add[i] + self.add[i];
        }
        out
    }

    fn apply(self, c: &swf::Color) -> tiny_skia::Color {
        let ch =
            |i: usize, v: u8| ((f32::from(v) * self.mul[i] + self.add[i]) / 255.0).clamp(0.0, 1.0);
        tiny_skia::Color::from_rgba(ch(0, c.r), ch(1, c.g), ch(2, c.b), ch(3, c.a))
            .unwrap_or(tiny_skia::Color::TRANSPARENT)
    }
}

fn matrix(m: &swf::Matrix) -> Transform {
    Transform::from_row(
        m.a.to_f64() as f32,
        m.b.to_f64() as f32,
        m.c.to_f64() as f32,
        m.d.to_f64() as f32,
        m.tx.get() as f32,
        m.ty.get() as f32,
    )
}

/// A shape's styles and edges, owned.
#[derive(Debug, Clone)]
struct ShapeData {
    bounds: [i32; 4],
    fills: Vec<FillStyle>,
    lines: Vec<(i32, FillStyle)>,
    records: Vec<ShapeRecord>,
}

/// One child on a sprite's first frame.
#[derive(Debug, Clone)]
struct Child {
    depth: u16,
    id: CharacterId,
    matrix: Transform,
    color: ColorFx,
    /// For a mask layer: the deepest layer it clips.
    clips_to: Option<u16>,
}

#[derive(Debug, Clone)]
enum Character {
    Shape(ShapeData),
    Sprite(Vec<Child>),
}

/// The drawable symbols of one SWF.
pub struct SwfIcons {
    characters: HashMap<CharacterId, Character>,
    symbols: HashMap<String, CharacterId>,
}

/// The exported symbol names of a SWF file, or `None` when it isn't one.
pub fn symbol_names(bytes: &[u8]) -> Option<Vec<String>> {
    if !matches!(bytes.get(..3), Some(b"CWS" | b"FWS")) {
        return None;
    }
    let buf = swf::decompress_swf(bytes).ok()?;
    let parsed = swf::parse_swf(&buf).ok()?;
    let mut names = Vec::new();
    for tag in &parsed.tags {
        if let Tag::SymbolClass(links) = tag {
            names.extend(
                links
                    .iter()
                    .map(|l| l.class_name.to_string_lossy(swf::UTF_8)),
            );
        }
    }
    Some(names)
}

/// The display list of frame `frame` (counting from 0) of a sprite's tags.
fn frame_at(tags: &[Tag<'_>], frame: u16) -> Vec<Child> {
    let mut children: HashMap<u16, Child> = HashMap::new();
    let mut shown = 0;
    for tag in tags {
        match tag {
            Tag::ShowFrame => {
                if shown == frame {
                    break;
                }
                shown += 1;
            }
            Tag::PlaceObject(p) => {
                let id = match p.action {
                    swf::PlaceObjectAction::Place(id) | swf::PlaceObjectAction::Replace(id) => {
                        Some(id)
                    }
                    _ => None,
                };
                let entry = if let Some(id) = id {
                    let child = children.entry(p.depth).or_insert(Child {
                        depth: p.depth,
                        id,
                        matrix: Transform::identity(),
                        color: ColorFx::IDENTITY,
                        clips_to: None,
                    });
                    child.id = id;
                    child
                } else if let Some(child) = children.get_mut(&p.depth) {
                    child
                } else {
                    continue;
                };
                if let Some(m) = &p.matrix {
                    entry.matrix = matrix(m);
                }
                if let Some(ct) = &p.color_transform {
                    entry.color = ColorFx::from_swf(ct);
                }
                if let Some(depth) = p.clip_depth {
                    entry.clips_to = Some(depth);
                }
            }
            Tag::RemoveObject(r) => {
                children.remove(&r.depth);
            }
            _ => {}
        }
    }
    let mut list: Vec<Child> = children.into_values().collect();
    list.sort_by_key(|c| c.depth);
    list
}

fn rect(r: &swf::Rectangle<swf::Twips>) -> [i32; 4] {
    [r.x_min.get(), r.y_min.get(), r.x_max.get(), r.y_max.get()]
}

impl SwfIcons {
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let buf = swf::decompress_swf(bytes).map_err(|e| format!("not a SWF: {e}"))?;
        let parsed = swf::parse_swf(&buf).map_err(|e| format!("SWF doesn't parse: {e}"))?;
        let mut characters = HashMap::new();
        let mut symbols = HashMap::new();
        for tag in &parsed.tags {
            match tag {
                Tag::DefineShape(s) => {
                    characters.insert(
                        s.id,
                        Character::Shape(ShapeData {
                            bounds: rect(&s.shape_bounds),
                            fills: s.styles.fill_styles.clone(),
                            lines: line_styles(&s.styles.line_styles),
                            records: s.shape.clone(),
                        }),
                    );
                }
                Tag::DefineMorphShape(m) => {
                    characters.insert(
                        m.id,
                        Character::Shape(ShapeData {
                            bounds: rect(&m.start.shape_bounds),
                            fills: m.start.fill_styles.clone(),
                            lines: line_styles(&m.start.line_styles),
                            records: m.start.shape.clone(),
                        }),
                    );
                }
                Tag::DefineSprite(s) => {
                    let middle = s.num_frames.saturating_sub(1) / 2;
                    characters.insert(s.id, Character::Sprite(frame_at(&s.tags, middle)));
                }
                Tag::SymbolClass(links) => {
                    for l in links {
                        symbols.insert(l.class_name.to_string_lossy(swf::UTF_8), l.id);
                    }
                }
                _ => {}
            }
        }
        Ok(Self {
            characters,
            symbols,
        })
    }

    pub fn has(&self, name: &str) -> bool {
        self.symbols.contains_key(name)
    }

    /// Draws a symbol, centred in a `size` pixel square.
    pub fn render(&self, name: &str, size: u32) -> Option<Pixmap> {
        let id = *self.symbols.get(name)?;
        let [x0, y0, x1, y1] = self.bounds(id, Transform::identity(), 0)?;
        let (w, h) = (x1 - x0, y1 - y0);
        if w <= 0.0 || h <= 0.0 {
            return None;
        }
        let scale = size as f32 / w.max(h);
        let fit = Transform::from_translate(
            (size as f32 - w * scale) / 2.0 - x0 * scale,
            (size as f32 - h * scale) / 2.0 - y0 * scale,
        )
        .pre_scale(scale, scale);
        let mut pixmap = Pixmap::new(size, size)?;
        self.draw(&mut pixmap, id, fit, ColorFx::IDENTITY, 0);
        Some(pixmap)
    }

    fn bounds(&self, id: CharacterId, tf: Transform, depth: usize) -> Option<[f32; 4]> {
        if depth > MAX_DEPTH {
            return None;
        }
        match self.characters.get(&id)? {
            Character::Shape(s) => {
                let [x0, y0, x1, y1] = s.bounds.map(|v| v as f32);
                let mut pts = [
                    Point::from_xy(x0, y0),
                    Point::from_xy(x1, y0),
                    Point::from_xy(x0, y1),
                    Point::from_xy(x1, y1),
                ];
                tf.map_points(&mut pts);
                Some(pts.iter().fold(
                    [f32::MAX, f32::MAX, f32::MIN, f32::MIN],
                    |[a, b, c, d], p| [a.min(p.x), b.min(p.y), c.max(p.x), d.max(p.y)],
                ))
            }
            // A mask's outline stands in for the layers it clips, since
            // nothing outside it shows.
            Character::Sprite(children) => children
                .iter()
                .filter(|c| !is_clipped(children, c))
                .filter_map(|c| self.bounds(c.id, tf.pre_concat(c.matrix), depth + 1))
                .reduce(|[a, b, c, d], [e, f, g, h]| [a.min(e), b.min(f), c.max(g), d.max(h)]),
        }
    }

    fn draw(&self, pixmap: &mut Pixmap, id: CharacterId, tf: Transform, fx: ColorFx, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        match self.characters.get(&id) {
            Some(Character::Shape(s)) => draw_shape(pixmap, s, tf, fx),
            Some(Character::Sprite(children)) => {
                for c in children {
                    if c.clips_to.is_some() {
                        self.draw_masked(pixmap, c, children, tf, fx, depth);
                    } else if !is_clipped(children, c) {
                        self.draw(
                            pixmap,
                            c.id,
                            tf.pre_concat(c.matrix),
                            fx.then(c.color),
                            depth + 1,
                        );
                    }
                }
            }
            None => {}
        }
    }
}

/// True when a mask layer in `children` clips `child`.
fn is_clipped(children: &[Child], child: &Child) -> bool {
    children.iter().any(|m| {
        m.clips_to
            .is_some_and(|last| child.depth > m.depth && child.depth <= last)
    })
}

impl SwfIcons {
    /// Draws the layers a mask clips onto their own pixmap, then onto
    /// `pixmap` through the mask's shape.
    fn draw_masked(
        &self,
        pixmap: &mut Pixmap,
        mask_layer: &Child,
        children: &[Child],
        tf: Transform,
        fx: ColorFx,
        depth: usize,
    ) {
        let last = mask_layer.clips_to.unwrap_or(mask_layer.depth);
        let mask_tf = tf.pre_concat(mask_layer.matrix);
        let (w, h) = (pixmap.width(), pixmap.height());
        let (Some(mut shape), Some(mut layer)) = (Pixmap::new(w, h), Pixmap::new(w, h)) else {
            return;
        };
        self.draw(
            &mut shape,
            mask_layer.id,
            mask_tf,
            ColorFx::IDENTITY,
            depth + 1,
        );
        for c in children
            .iter()
            .filter(|c| c.depth > mask_layer.depth && c.depth <= last)
        {
            self.draw(
                &mut layer,
                c.id,
                tf.pre_concat(c.matrix),
                fx.then(c.color),
                depth + 1,
            );
        }
        let mask = Mask::from_pixmap(shape.as_ref(), MaskType::Alpha);
        pixmap.draw_pixmap(
            0,
            0,
            layer.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            Some(&mask),
        );
    }
}

type Pt = (i32, i32);

#[derive(Debug, Clone, Copy)]
struct Edge {
    from: Pt,
    ctrl: Option<Pt>,
    to: Pt,
}

impl Edge {
    fn reversed(self) -> Self {
        Self {
            from: self.to,
            ctrl: self.ctrl,
            to: self.from,
        }
    }
}

fn add_edge(pb: &mut PathBuilder, e: &Edge) {
    let p = |(x, y): Pt| (x as f32, y as f32);
    let (tx, ty) = p(e.to);
    match e.ctrl {
        Some(c) => {
            let (cx, cy) = p(c);
            pb.quad_to(cx, cy, tx, ty);
        }
        None => pb.line_to(tx, ty),
    }
}

/// Joins a fill's edges into closed outlines: Flash stores each edge once
/// with the fills on its left and right, so the outlines have to be found
/// again by chaining edges end to start.
fn fill_path(mut edges: Vec<Edge>) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    while let Some(first) = edges.pop() {
        pb.move_to(first.from.0 as f32, first.from.1 as f32);
        add_edge(&mut pb, &first);
        let mut at = first.to;
        while at != first.from {
            let Some(i) = edges.iter().position(|e| e.from == at) else {
                break;
            };
            let e = edges.swap_remove(i);
            add_edge(&mut pb, &e);
            at = e.to;
        }
        pb.close();
    }
    pb.finish()
}

fn line_path(edges: &[Edge]) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    let mut at = None;
    for e in edges {
        if at != Some(e.from) {
            pb.move_to(e.from.0 as f32, e.from.1 as f32);
        }
        add_edge(&mut pb, e);
        at = Some(e.to);
    }
    pb.finish()
}

fn shader(fill: &FillStyle, fx: ColorFx) -> Option<Shader<'static>> {
    let stops = |g: &swf::Gradient| {
        g.records
            .iter()
            .map(|r| GradientStop::new(f32::from(r.ratio) / 255.0, fx.apply(&r.color)))
            .collect::<Vec<_>>()
    };
    let spread = |g: &swf::Gradient| match g.spread {
        swf::GradientSpread::Pad => SpreadMode::Pad,
        swf::GradientSpread::Reflect => SpreadMode::Reflect,
        swf::GradientSpread::Repeat => SpreadMode::Repeat,
    };
    // Flash gradients span -16384 to 16384 twips before their matrix.
    const HALF: f32 = 16384.0;
    match fill {
        FillStyle::Color(c) => Some(Shader::SolidColor(fx.apply(c))),
        FillStyle::LinearGradient(g) => LinearGradient::new(
            Point::from_xy(-HALF, 0.0),
            Point::from_xy(HALF, 0.0),
            stops(g),
            spread(g),
            matrix(&g.matrix),
        ),
        FillStyle::RadialGradient(g) | FillStyle::FocalGradient { gradient: g, .. } => {
            RadialGradient::new(
                Point::from_xy(0.0, 0.0),
                0.0,
                Point::from_xy(0.0, 0.0),
                HALF,
                stops(g),
                spread(g),
                matrix(&g.matrix),
            )
        }
        FillStyle::Bitmap { .. } => None,
    }
}

fn paint(fill: &FillStyle, fx: ColorFx) -> Option<Paint<'static>> {
    Some(Paint {
        shader: shader(fill, fx)?,
        ..Paint::default()
    })
}

type Lines = [(i32, FillStyle)];

/// Fills, then lines, for one run of a shape's records: a style change
/// with new styles starts a new run, with its own style lists.
fn draw_run(
    pixmap: &mut Pixmap,
    (fills, lines): (&[FillStyle], &Lines),
    fill_edges: Vec<Vec<Edge>>,
    line_edges: Vec<Vec<Edge>>,
    tf: Transform,
    fx: ColorFx,
) {
    for (fill, edges) in fills.iter().zip(fill_edges) {
        if let (Some(path), Some(paint)) = (fill_path(edges), paint(fill, fx)) {
            pixmap.fill_path(&path, &paint, FillRule::Winding, tf, None);
        }
    }
    for ((width, fill), edges) in lines.iter().zip(line_edges) {
        if let (Some(path), Some(paint)) = (line_path(&edges), paint(fill, fx)) {
            let stroke = Stroke {
                // At least one Flash pixel (20 twips).
                width: (*width).max(20) as f32,
                line_cap: tiny_skia::LineCap::Round,
                line_join: tiny_skia::LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(&path, &paint, &stroke, tf, None);
        }
    }
}

fn line_styles(styles: &[swf::LineStyle]) -> Vec<(i32, FillStyle)> {
    styles
        .iter()
        .map(|l| (l.width().get(), l.fill_style().clone()))
        .collect()
}

fn draw_shape(pixmap: &mut Pixmap, s: &ShapeData, tf: Transform, fx: ColorFx) {
    let mut fills: Vec<FillStyle> = s.fills.clone();
    let mut lines: Vec<(i32, FillStyle)> = s.lines.clone();
    let mut fill_edges = vec![Vec::new(); fills.len()];
    let mut line_edges = vec![Vec::new(); lines.len()];
    let (mut fill0, mut fill1, mut line) = (0usize, 0usize, 0usize);
    let mut at: Pt = (0, 0);
    for record in &s.records {
        let edge = match record {
            ShapeRecord::StyleChange(c) => {
                if let Some(styles) = &c.new_styles {
                    draw_run(
                        pixmap,
                        (&fills, &lines),
                        std::mem::take(&mut fill_edges),
                        std::mem::take(&mut line_edges),
                        tf,
                        fx,
                    );
                    fills = styles.fill_styles.clone();
                    lines = line_styles(&styles.line_styles);
                    fill_edges = vec![Vec::new(); fills.len()];
                    line_edges = vec![Vec::new(); lines.len()];
                    (fill0, fill1, line) = (0, 0, 0);
                }
                if let Some(p) = &c.move_to {
                    at = (p.x.get(), p.y.get());
                }
                if let Some(f) = c.fill_style_0 {
                    fill0 = f as usize;
                }
                if let Some(f) = c.fill_style_1 {
                    fill1 = f as usize;
                }
                if let Some(l) = c.line_style {
                    line = l as usize;
                }
                continue;
            }
            ShapeRecord::StraightEdge { delta } => Edge {
                from: at,
                ctrl: None,
                to: (at.0 + delta.dx.get(), at.1 + delta.dy.get()),
            },
            ShapeRecord::CurvedEdge {
                control_delta,
                anchor_delta,
            } => {
                let ctrl = (at.0 + control_delta.dx.get(), at.1 + control_delta.dy.get());
                Edge {
                    from: at,
                    ctrl: Some(ctrl),
                    to: (
                        ctrl.0 + anchor_delta.dx.get(),
                        ctrl.1 + anchor_delta.dy.get(),
                    ),
                }
            }
        };
        at = edge.to;
        if let Some(edges) = fill1.checked_sub(1).and_then(|i| fill_edges.get_mut(i)) {
            edges.push(edge);
        }
        if let Some(edges) = fill0.checked_sub(1).and_then(|i| fill_edges.get_mut(i)) {
            edges.push(edge.reversed());
        }
        if let Some(edges) = line.checked_sub(1).and_then(|i| line_edges.get_mut(i)) {
            edges.push(edge);
        }
    }
    draw_run(pixmap, (&fills, &lines), fill_edges, line_edges, tf, fx);
}

/// Where the Artix Game Launcher keeps its cache, if it's there.
pub fn launcher_cache() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    let dir = PathBuf::from(appdata)
        .join("Artix Game Launcher")
        .join("Cache");
    dir.is_dir().then_some(dir)
}

/// Bumped when the drawing changes, so icons drawn by an older build are
/// drawn again instead of reused.
const DRAWING_VERSION: u32 = 2;

/// Where BattleBook keeps the icons it drew.
pub fn icon_dir() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("XDG_CACHE_HOME"))?;
    Some(
        PathBuf::from(base)
            .join("BattleBook")
            .join("icons")
            .join(format!("v{DRAWING_VERSION}")),
    )
}

/// A file name for a symbol: letters, digits, `-` and `_` kept, the rest
/// turned into `_`.
fn file_name(symbol: &str) -> String {
    let safe: String = symbol
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{safe}.png")
}

#[derive(Default)]
struct State {
    /// By `icon` field: the PNG, or `None` when it can't be drawn.
    done: HashMap<String, Option<PathBuf>>,
    asked: HashSet<String>,
}

/// Draws icons on a background thread as the widgets ask for them.
#[derive(Clone)]
pub struct IconLibrary {
    state: Arc<Mutex<State>>,
    ask: Sender<String>,
}

impl IconLibrary {
    /// Starts the worker on the launcher's cache, drawing into `out`.
    pub fn start(cache: PathBuf, out: PathBuf) -> Self {
        let state = Arc::new(Mutex::new(State::default()));
        let (ask, asked) = channel();
        let worker = state.clone();
        std::thread::spawn(move || run(&cache, &out, &asked, &worker));
        Self { state, ask }
    }

    /// Starts on the usual folders, or gives `None` when the launcher's
    /// cache isn't there (letter chips only).
    pub fn start_default() -> Option<Self> {
        Some(Self::start(launcher_cache()?, icon_dir()?))
    }

    /// The icon for an aura's `icon` field once it's drawn. The first call
    /// asks the worker for it.
    pub fn get(&self, field: &str) -> Option<PathBuf> {
        let mut state = self.state.lock().ok()?;
        if let Some(done) = state.done.get(field) {
            return done.clone();
        }
        if state.asked.insert(field.to_string()) {
            let _ = self.ask.send(field.to_string());
        }
        None
    }
}

/// Cached SWF files by symbol, built on the first request.
fn index(cache: &Path) -> HashMap<String, PathBuf> {
    let mut by_symbol = HashMap::new();
    let Ok(entries) = std::fs::read_dir(cache) else {
        return by_symbol;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        for name in symbol_names(&bytes).unwrap_or_default() {
            by_symbol.entry(name).or_insert_with(|| path.clone());
        }
    }
    by_symbol
}

fn run(cache: &Path, out: &Path, asked: &Receiver<String>, state: &Mutex<State>) {
    let mut by_symbol: Option<HashMap<String, PathBuf>> = None;
    let mut loaded: HashMap<PathBuf, Option<SwfIcons>> = HashMap::new();
    let _ = std::fs::create_dir_all(out);
    for field in asked {
        let mut drawn = None;
        for symbol in icon_candidates(&field) {
            let png = out.join(file_name(symbol));
            if png.is_file() {
                drawn = Some(png);
                break;
            }
            let by_symbol = by_symbol.get_or_insert_with(|| index(cache));
            let Some(file) = by_symbol.get(symbol) else {
                continue;
            };
            let swf = loaded.entry(file.clone()).or_insert_with(|| {
                std::fs::read(file)
                    .ok()
                    .and_then(|b| SwfIcons::read(&b).ok())
            });
            let Some(pixmap) = swf.as_ref().and_then(|s| s.render(symbol, ICON_PIXELS)) else {
                continue;
            };
            if pixmap.save_png(&png).is_ok() {
                drawn = Some(png);
                break;
            }
        }
        if let Ok(mut s) = state.lock() {
            s.done.insert(field, drawn);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use swf::{
        Color, Fixed8, Header, Rectangle, Shape, ShapeFlag, ShapeStyles, StyleChangeData,
        SymbolClassLink, Twips,
    };

    #[test]
    fn candidates_skip_the_placeholders_and_try_the_last_layer_first() {
        assert_eq!(icon_candidates("i,i,i,i,i,LoO1"), ["LoO1"]);
        assert_eq!(icon_candidates("imr2,iihelm"), ["iihelm", "imr2"]);
        assert_eq!(icon_candidates("apal2"), ["apal2"]);
        assert!(icon_candidates("").is_empty());
        assert_eq!(file_name("a/b.c"), "a_b_c.png");
    }

    /// A SWF whose `RedBox` sprite holds a 20 by 20 pixel red square.
    fn red_box_swf() -> Vec<u8> {
        let tw = |px: i32| Twips::new(px * 20);
        let shape = Shape {
            version: 1,
            id: 1,
            shape_bounds: Rectangle {
                x_min: tw(0),
                x_max: tw(20),
                y_min: tw(0),
                y_max: tw(20),
            },
            edge_bounds: Rectangle {
                x_min: tw(0),
                x_max: tw(20),
                y_min: tw(0),
                y_max: tw(20),
            },
            flags: ShapeFlag::empty(),
            styles: ShapeStyles {
                fill_styles: vec![FillStyle::Color(Color {
                    r: 255,
                    g: 0,
                    b: 0,
                    a: 255,
                })],
                line_styles: vec![],
            },
            shape: vec![
                ShapeRecord::StyleChange(Box::new(StyleChangeData {
                    move_to: Some(swf::Point::new(tw(0), tw(0))),
                    fill_style_0: None,
                    fill_style_1: Some(1),
                    line_style: None,
                    new_styles: None,
                })),
                ShapeRecord::StraightEdge {
                    delta: swf::PointDelta::new(tw(20), tw(0)),
                },
                ShapeRecord::StraightEdge {
                    delta: swf::PointDelta::new(tw(0), tw(20)),
                },
                ShapeRecord::StraightEdge {
                    delta: swf::PointDelta::new(tw(-20), tw(0)),
                },
                ShapeRecord::StraightEdge {
                    delta: swf::PointDelta::new(tw(0), tw(-20)),
                },
            ],
        };
        let place = swf::PlaceObject {
            version: 2,
            action: swf::PlaceObjectAction::Place(1),
            depth: 1,
            matrix: None,
            color_transform: None,
            ratio: None,
            name: None,
            clip_depth: None,
            class_name: None,
            filters: None,
            background_color: None,
            blend_mode: None,
            clip_actions: None,
            has_image: false,
            is_bitmap_cached: None,
            is_visible: None,
            amf_data: None,
        };
        let tags = vec![
            Tag::DefineShape(Box::new(shape)),
            Tag::DefineSprite(swf::Sprite {
                id: 2,
                num_frames: 1,
                tags: vec![Tag::PlaceObject(Box::new(place)), Tag::ShowFrame],
            }),
            Tag::SymbolClass(vec![SymbolClassLink {
                id: 2,
                class_name: swf::SwfStr::from_utf8_str("RedBox"),
            }]),
            Tag::ShowFrame,
        ];
        let header = Header {
            compression: swf::Compression::Zlib,
            version: 10,
            stage_size: Rectangle {
                x_min: tw(0),
                x_max: tw(100),
                y_min: tw(0),
                y_max: tw(100),
            },
            frame_rate: Fixed8::from_f32(24.0),
            num_frames: 1,
        };
        let mut out = Vec::new();
        swf::write_swf(&header, &tags, &mut out).unwrap();
        out
    }

    #[test]
    fn a_mask_clips_the_layers_under_it_and_sets_the_size() {
        // RedBox's square, masked by a copy of itself squeezed to its left
        // half: only that half shows, and it fills the icon's height.
        let mut icons = SwfIcons::read(&red_box_swf()).unwrap();
        let half = Transform::from_scale(0.5, 1.0);
        icons.characters.insert(
            3,
            Character::Sprite(vec![
                Child {
                    depth: 1,
                    id: 1,
                    matrix: half,
                    color: ColorFx::IDENTITY,
                    clips_to: Some(2),
                },
                Child {
                    depth: 2,
                    id: 1,
                    matrix: Transform::identity(),
                    color: ColorFx::IDENTITY,
                    clips_to: None,
                },
            ]),
        );
        icons.symbols.insert("Masked".into(), 3);
        let pixmap = icons.render("Masked", ICON_PIXELS).unwrap();
        let mid = ICON_PIXELS / 2;
        // The visible half is centred, so the icon's middle is red and its
        // left and right edges are empty.
        assert_eq!(pixmap.pixel(mid, mid).unwrap().red(), 255);
        assert_eq!(pixmap.pixel(1, mid).unwrap().alpha(), 0);
        assert_eq!(pixmap.pixel(ICON_PIXELS - 2, mid).unwrap().alpha(), 0);
    }

    #[test]
    fn a_symbol_is_found_and_drawn_to_fill_the_icon() {
        let bytes = red_box_swf();
        assert_eq!(symbol_names(&bytes).unwrap(), ["RedBox"]);
        assert!(symbol_names(b"not a swf").is_none());

        let icons = SwfIcons::read(&bytes).unwrap();
        assert!(icons.has("RedBox"));
        let pixmap = icons.render("RedBox", ICON_PIXELS).unwrap();
        let middle = pixmap.pixel(ICON_PIXELS / 2, ICON_PIXELS / 2).unwrap();
        assert_eq!(
            (middle.red(), middle.green(), middle.blue(), middle.alpha()),
            (255, 0, 0, 255)
        );
        assert!(icons.render("Missing", ICON_PIXELS).is_none());
    }

    #[test]
    fn the_library_draws_from_a_cache_folder_and_reports_misses() {
        let root = std::env::temp_dir().join(format!("battlebook-icons-{}", std::process::id()));
        let cache = root.join("cache");
        let out = root.join("out");
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(cache.join("f_000001"), red_box_swf()).unwrap();
        std::fs::write(cache.join("f_000002"), b"\x89PNG not a swf").unwrap();

        let library = IconLibrary::start(cache, out.clone());
        let wait = |field: &str| {
            for _ in 0..200 {
                if let Some(done) = library.state.lock().unwrap().done.get(field) {
                    return done.clone();
                }
                library.get(field);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!("the worker never answered for {field}");
        };
        let png = wait("i,i,RedBox").unwrap();
        assert_eq!(png, out.join("RedBox.png"));
        assert!(png.is_file());
        assert_eq!(library.get("i,i,RedBox"), Some(png));
        assert_eq!(wait("i,NotThere"), None);
        std::fs::remove_dir_all(&root).ok();
    }
}
