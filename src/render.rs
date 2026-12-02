//! WebGL2 renderer: one full-screen triangle and a ray-tracing fragment shader.

use crate::camera::{Camera, TAN_HALF_FOV};
use crate::geo::Layers;
use crate::lines::{lod_for, LineLevels, LineSet};
use crate::projection::{self, Blend, Projection, FLAT_ZOOM};
use crate::quality::scaled_size;
use crate::view::Layer;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    HtmlCanvasElement, WebGl2RenderingContext as GL, WebGlBuffer, WebGlFramebuffer, WebGlProgram,
    WebGlShader, WebGlTexture, WebGlUniformLocation, WebGlVertexArrayObject,
};

pub(crate) const VERT_SRC: &str = include_str!(concat!(env!("OUT_DIR"), "/shaders/globe.vert"));
const FRAG_SRC: &str = include_str!(concat!(env!("OUT_DIR"), "/shaders/globe.frag"));
const SPACE_FRAG_SRC: &str = include_str!(concat!(env!("OUT_DIR"), "/shaders/space.frag"));
const BLIT_FRAG_SRC: &str = include_str!(concat!(env!("OUT_DIR"), "/shaders/blit.frag"));
const MORPH_VERT_SRC: &str = include_str!(concat!(env!("OUT_DIR"), "/shaders/morph.vert"));
const LINE_VERT_SRC: &str = include_str!(concat!(env!("OUT_DIR"), "/shaders/line.vert"));
const LINE_FRAG_SRC: &str = include_str!(concat!(env!("OUT_DIR"), "/shaders/line.frag"));

/// Line widths in CSS pixels (multiplied by the device pixel ratio).
/// Entries of `u_theme` in `globe.frag`: the thematic classes and the fill
/// palette share it.
pub const THEME_SLOTS: usize = 12;
const COAST_WIDTH: f32 = 1.0;
const BORDER_WIDTH: f32 = 1.25;
/// Most classes of overlay lines (the line target's alpha holds 1..=16;
/// `u_lineColors` in `globe.frag` has as many entries).
pub const MAX_LINE_CLASSES: usize = 16;
const _: () = assert!(
    MAX_LINE_CLASSES <= 255,
    "the class is a byte of the line target"
);

/// One class of overlay lines (the historical map's dated roads, rivers,
/// routes): its geometry, color and width in CSS pixels.
#[derive(Clone)]
pub struct LineClass {
    pub levels: std::rc::Rc<LineLevels>,
    pub color: [u8; 3],
    pub width: f32,
}

// EXT_texture_filter_anisotropic
const TEXTURE_MAX_ANISOTROPY_EXT: u32 = 0x84FE;
const MAX_TEXTURE_MAX_ANISOTROPY_EXT: u32 = 0x84FF;

/// What the texture-size choice depends on. Gathered from the browser by
/// [`Renderer::detect_device`]; kept plain so the policy is unit testable.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeviceInfo {
    /// `gl.MAX_TEXTURE_SIZE`.
    pub max_texture_size: u32,
    /// `navigator.deviceMemory` in GB (Chrome only, capped at 8).
    pub device_memory_gb: Option<f64>,
    /// Primary pointer is coarse (a touch screen: phones and tablets).
    pub coarse_pointer: bool,
}

/// Forces a tier regardless of the device (`?tex=low` / `?tex=high`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TierOverride {
    Low,
    High,
}

/// Sizes of the two GL textures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextureBudget {
    /// Map texture width (height is half). R8 with a full mip chain.
    pub map_width: u32,
    /// Country-ID raster width (height is half). R8, no mipmaps.
    pub ids_width: usize,
    /// Glacier-mask width (height is half): half the map width. R8 with a
    /// full mip chain (10.7 MB at 4096 wide, 2.7 MB at 2048 wide).
    pub ice_width: u32,
    /// Satellite imagery width (height is half). RGBA8 with a full mip
    /// chain, allocated only when the Imagery layer is first selected.
    pub imagery_width: u32,
    /// Detail tile slots for the image layers (258x258 RGBA8 each: 256 plus
    /// a border, no mipmaps; see `docs/tile-streaming.md`), allocated when
    /// the first tile arrives: 96 (24.4 MB) on desktops, 32 (8.1 MB) on the
    /// small tier.
    pub tile_slots: u32,
}

/// Devices with at most this much RAM take the small tier.
const LOW_MEMORY_GB: f64 = 4.0;

/// Screen pixels (CSS) per country-ID texel at which political fills start
/// to fade, and at which they are gone. The ID raster is coarse (about 10 km
/// per texel on the high tier, 20 km on the low one) and its edges can sit up
/// to half a texel off the vector borders, so at close zoom the fills fade out
/// and the borders carry the map.
pub const FILL_FADE_START_PX: f64 = 6.0;
pub const FILL_FADE_END_PX: f64 = 12.0;

/// How strongly to draw the political fills, 0..1, for this view and an ID
/// raster `ids_width` texels around the equator. Measured at the screen
/// center through `Camera::pick`, so it holds for the globe, every flat
/// projection and any bearing. 1 when the center is off the map or anything
/// is not finite. At 0 the shader skips the fill lookups entirely.
pub fn political_fill_amount(cam: &Camera, ids_width: usize) -> f64 {
    const STEP: f64 = 4.0; // pixels between the two picks
    let (cx, cy) = (cam.width / 2.0, cam.height / 2.0);
    let (Some(a), Some(b)) = (cam.pick(cx, cy - STEP / 2.0), cam.pick(cx, cy + STEP / 2.0)) else {
        return 1.0;
    };
    let (va, vb) = (
        crate::camera::spherical(a.0, a.1),
        crate::camera::spherical(b.0, b.1),
    );
    let d = (va[0] - vb[0]).hypot(va[1] - vb[1]).hypot(va[2] - vb[2]);
    let angle_per_px = 2.0 * (d / 2.0).clamp(0.0, 1.0).asin() / STEP;
    let texel = 2.0 * std::f64::consts::PI / ids_width.max(1) as f64;
    let px_per_texel = texel / angle_per_px;
    if !px_per_texel.is_finite() {
        return if px_per_texel == f64::INFINITY {
            0.0
        } else {
            1.0
        };
    }
    let t = ((px_per_texel - FILL_FADE_START_PX) / (FILL_FADE_END_PX - FILL_FADE_START_PX))
        .clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// Pick texture sizes. Capable desktops keep 8192 (crisp coastlines at the
/// closest zoom). Touch devices, low-memory devices and GPUs limited to 4096
/// get a 4096 map (about 11 MB with mips) and a 2048 ID raster (2 MB): at
/// phone resolutions a 4096-wide map still has more texels than the globe
/// has screen pixels at the default zoom. Both are clamped to the GPU limit.
pub fn choose_budget(d: &DeviceInfo, forced: Option<TierOverride>) -> TextureBudget {
    let low = match forced {
        Some(TierOverride::Low) => true,
        Some(TierOverride::High) => false,
        None => {
            d.coarse_pointer
                || d.max_texture_size < 8192
                || d.device_memory_gb.is_some_and(|m| m <= LOW_MEMORY_GB)
        }
    };
    let (map, ids, imagery, tile_slots) = if low {
        (4096, 2048, 2048, 32)
    } else {
        (8192, 4096, 4096, 96)
    };
    // Largest power of two the GPU supports (at least 1024).
    let cap = if d.max_texture_size >= 1024 {
        1 << (31 - d.max_texture_size.leading_zeros())
    } else {
        1024
    };
    TextureBudget {
        map_width: map.min(cap),
        ids_width: (ids as u32).min(cap) as usize,
        ice_width: map.min(cap) / 2,
        imagery_width: imagery.min(cap),
        tile_slots,
    }
}

/// GPU bytes for the detail tile array.
pub fn tile_bytes(b: &TextureBudget) -> u64 {
    let t = crate::tiles::TILE_STORED as u64;
    b.tile_slots as u64 * t * t * 4
}

/// GPU bytes for the satellite imagery (RGBA8, full mip chain), which exists
/// only once the Imagery layer has been opened: 44.7 MB at 4096 wide, 11.2 MB
/// at 2048 wide.
pub fn imagery_bytes(b: &TextureBudget) -> u64 {
    let (mut w, mut h) = (b.imagery_width as u64, b.imagery_width as u64 / 2);
    let mut total = 0;
    loop {
        total += w * h * 4;
        if w == 1 && h == 1 {
            break;
        }
        w = (w / 2).max(1);
        h = (h / 2).max(1);
    }
    total
}

/// GPU bytes for the map texture (R8, full mip chain) and the ID raster
/// (R8). The mip chain adds a third of the base level.
pub fn budget_bytes(b: &TextureBudget) -> (u64, u64) {
    let (w, h) = (b.map_width as u64, b.map_width as u64 / 2);
    let mut map = 0;
    let (mut lw, mut lh) = (w, h);
    loop {
        map += lw * lh;
        if lw == 1 && lh == 1 {
            break;
        }
        lw = (lw / 2).max(1);
        lh = (lh / 2).max(1);
    }
    let ids = (b.ids_width as u64) * (b.ids_width as u64 / 2);
    (map, ids)
}

/// GPU bytes for the glacier mask (R8, full mip chain).
pub fn ice_bytes(b: &TextureBudget) -> u64 {
    let (mut w, mut h) = (b.ice_width as u64, b.ice_width as u64 / 2);
    let mut total = 0;
    loop {
        total += w * h;
        if w == 1 && h == 1 {
            break;
        }
        w = (w / 2).max(1);
        h = (h / 2).max(1);
    }
    total
}

/// Parse the value of the `tex` query parameter.
pub fn parse_tier(search: &str) -> Option<TierOverride> {
    search
        .trim_start_matches('?')
        .split('&')
        .find_map(|kv| match kv {
            "tex=low" => Some(TierOverride::Low),
            "tex=high" => Some(TierOverride::High),
            _ => None,
        })
}

/// True if the `debug=ctxloss` query flag is present. It enables the hidden
/// context-loss key (see [`Renderer::debug_toggle_context_loss`]).
pub fn parse_debug_ctxloss(search: &str) -> bool {
    search
        .trim_start_matches('?')
        .split('&')
        .any(|kv| kv == "debug=ctxloss")
}

struct Uniforms {
    res: Option<WebGlUniformLocation>,
    dist: Option<WebGlUniformLocation>,
    tan_half_fov: Option<WebGlUniformLocation>,
    rot: Option<WebGlUniformLocation>,
    map: Option<WebGlUniformLocation>,
    lines: Option<WebGlUniformLocation>,
    has_map: Option<WebGlUniformLocation>,
    grid_step: Option<WebGlUniformLocation>,
    dpr: Option<WebGlUniformLocation>,
    layer: Option<WebGlUniformLocation>,
    imagery: Option<WebGlUniformLocation>,
    has_imagery: Option<WebGlUniformLocation>,
    image_emissive: Option<WebGlUniformLocation>,
    tiles: Option<WebGlUniformLocation>,
    pages: Option<WebGlUniformLocation>,
    tiles_on: Option<WebGlUniformLocation>,
    tile_levels: Option<WebGlUniformLocation>,
    ids: Option<WebGlUniformLocation>,
    ids_detail: Option<WebGlUniformLocation>,
    id_win: Option<WebGlUniformLocation>,
    ice: Option<WebGlUniformLocation>,
    highlight: Option<WebGlUniformLocation>,
    id_color: Option<WebGlUniformLocation>,
    theme: Option<WebGlUniformLocation>,
    fill_theme: Option<WebGlUniformLocation>,
    density_ramp: Option<WebGlUniformLocation>,
    line_colors: Option<WebGlUniformLocation>,
    political: Option<WebGlUniformLocation>,
    sun: Option<WebGlUniformLocation>,
    sun_on: Option<WebGlUniformLocation>,
    bounds: Option<WebGlUniformLocation>,
    scale: Option<WebGlUniformLocation>,
    mode: Option<WebGlUniformLocation>,
    proj: Option<WebGlUniformLocation>,
    flat_px: Option<WebGlUniformLocation>,
    cy: Option<WebGlUniformLocation>,
    lon0: Option<WebGlUniformLocation>,
    globe: Option<WebGlUniformLocation>,
    // Only in morph.vert.
    proj_a: Option<WebGlUniformLocation>,
    proj_b: Option<WebGlUniformLocation>,
    blend_mix: Option<WebGlUniformLocation>,
    cy_ab: Option<WebGlUniformLocation>,
}

impl Uniforms {
    /// Locations in `program`; those it does not declare are `None`.
    fn lookup(gl: &GL, program: &WebGlProgram) -> Self {
        let u = |name: &str| gl.get_uniform_location(program, name);
        Uniforms {
            res: u("u_res"),
            dist: u("u_dist"),
            tan_half_fov: u("u_tanHalfFov"),
            rot: u("u_rot"),
            map: u("u_map"),
            lines: u("u_lines"),
            has_map: u("u_hasMap"),
            grid_step: u("u_gridStep"),
            dpr: u("u_dpr"),
            layer: u("u_layer"),
            imagery: u("u_imagery"),
            has_imagery: u("u_hasImagery"),
            image_emissive: u("u_imageEmissive"),
            tiles: u("u_tiles"),
            pages: u("u_pages"),
            tiles_on: u("u_tilesOn"),
            tile_levels: u("u_tileLevels"),
            ids: u("u_ids"),
            ids_detail: u("u_idsDetail"),
            id_win: u("u_idWin"),
            ice: u("u_ice"),
            highlight: u("u_highlight"),
            id_color: u("u_idColor"),
            theme: u("u_theme"),
            fill_theme: u("u_fillTheme"),
            density_ramp: u("u_densityRamp"),
            line_colors: u("u_lineColors"),
            political: u("u_political"),
            sun: u("u_sun"),
            sun_on: u("u_sunOn"),
            bounds: u("u_bounds"),
            scale: u("u_scale"),
            mode: u("u_mode"),
            proj: u("u_proj"),
            flat_px: u("u_flatPx"),
            cy: u("u_cy"),
            lon0: u("u_lon0"),
            globe: u("u_globe"),
            proj_a: u("u_projA"),
            proj_b: u("u_projB"),
            blend_mix: u("u_mix"),
            cy_ab: u("u_cyAB"),
        }
    }
}

/// The globe <-> flat morph mesh: a 1 degree lat/lon grid.
struct MorphMesh {
    vao: WebGlVertexArrayObject,
    indices: i32,
    program: WebGlProgram,
    uniforms: Uniforms,
}

/// Fills the screen with space and stars; the globe quad is drawn over it.
struct SpacePass {
    program: WebGlProgram,
    bounds: Option<WebGlUniformLocation>,
    dpr: Option<WebGlUniformLocation>,
    scale: Option<WebGlUniformLocation>,
}

/// Upscales the reduced-resolution globe render onto the canvas.
struct BlitPass {
    program: WebGlProgram,
    bounds: Option<WebGlUniformLocation>,
    src: Option<WebGlUniformLocation>,
    res: Option<WebGlUniformLocation>,
}

/// RGBA8 render target for the reduced-resolution globe pass.
struct ColorTarget {
    fbo: WebGlFramebuffer,
    tex: WebGlTexture,
    w: i32,
    h: i32,
}

/// NDC rectangle covering the whole screen.
const FULL_SCREEN: [f32; 4] = [-1.0, -1.0, 1.0, 1.0];
/// Space color, same as the base of `space()` in the shaders.
const SPACE_COLOR: [f32; 3] = [0.006, 0.010, 0.024];

struct LineUniforms {
    res: Option<WebGlUniformLocation>,
    dist: Option<WebGlUniformLocation>,
    tan_half_fov: Option<WebGlUniformLocation>,
    rot: Option<WebGlUniformLocation>,
    width: Option<WebGlUniformLocation>,
    strength: Option<WebGlUniformLocation>,
    lon0: Option<WebGlUniformLocation>,
    proj_a: Option<WebGlUniformLocation>,
    proj_b: Option<WebGlUniformLocation>,
    blend_mix: Option<WebGlUniformLocation>,
    cy_ab: Option<WebGlUniformLocation>,
    flat_px: Option<WebGlUniformLocation>,
    shift: Option<WebGlUniformLocation>,
    clip: Option<WebGlUniformLocation>,
    class: Option<WebGlUniformLocation>,
}

/// Program and shared quad corners for the line pass.
struct LinePass {
    program: WebGlProgram,
    uniforms: LineUniforms,
    /// Four corners of the instanced quad (triangle strip).
    corners: WebGlBuffer,
}

impl LinePass {
    fn create(gl: &GL) -> Result<Self, JsValue> {
        let vs = compile(gl, GL::VERTEX_SHADER, LINE_VERT_SRC)?;
        let fs = compile(gl, GL::FRAGMENT_SHADER, LINE_FRAG_SRC)?;
        let program = link(gl, &vs, &fs)?;
        let lu = |name: &str| gl.get_uniform_location(&program, name);
        let uniforms = LineUniforms {
            res: lu("u_res"),
            dist: lu("u_dist"),
            tan_half_fov: lu("u_tanHalfFov"),
            rot: lu("u_rot"),
            width: lu("u_width"),
            strength: lu("u_strength"),
            class: lu("u_class"),
            lon0: lu("u_lon0"),
            proj_a: lu("u_projA"),
            proj_b: lu("u_projB"),
            blend_mix: lu("u_mix"),
            cy_ab: lu("u_cyAB"),
            flat_px: lu("u_flatPx"),
            shift: lu("u_shift"),
            clip: lu("u_clip"),
        };
        let corners = gl.create_buffer().ok_or("failed to create buffer")?;
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&corners));
        let quad = js_sys::Float32Array::from(&[0.0f32, -1.0, 0.0, 1.0, 1.0, -1.0, 1.0, 1.0][..]);
        gl.buffer_data_with_array_buffer_view(GL::ARRAY_BUFFER, &quad, GL::STATIC_DRAW);
        Ok(Self {
            program,
            uniforms,
            corners,
        })
    }
}

/// One level of detail of one line layer, uploaded.
struct LineBuf {
    vao: WebGlVertexArrayObject,
    buf: WebGlBuffer,
    segments: i32,
}

/// Uploaded line geometry, one buffer per level of detail.
struct LineGpu {
    coast: Vec<LineBuf>,
    borders: Vec<LineBuf>,
}

/// Screen-sized RGBA8 render target for the line pass (R coast, G borders,
/// B overlay lines, A the overlay line's class, 0 for none).
struct LineTarget {
    fbo: WebGlFramebuffer,
    tex: WebGlTexture,
    w: i32,
    h: i32,
}

fn upload_levels(gl: &GL, pass: &LinePass, levels: &LineLevels) -> Result<Vec<LineBuf>, JsValue> {
    let mut out = Vec::with_capacity(levels.levels.len());
    for data in &levels.levels {
        let vao = gl.create_vertex_array().ok_or("failed to create VAO")?;
        let buf = gl.create_buffer().ok_or("failed to create buffer")?;
        gl.bind_vertex_array(Some(&vao));
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&pass.corners));
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_with_i32(0, 2, GL::FLOAT, false, 0, 0);
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&buf));
        let arr = js_sys::Float32Array::from(data.as_slice());
        gl.buffer_data_with_array_buffer_view(GL::ARRAY_BUFFER, &arr, GL::STATIC_DRAW);
        for (loc, offset) in [(1u32, 0), (2, 12)] {
            gl.enable_vertex_attrib_array(loc);
            gl.vertex_attrib_pointer_with_i32(loc, 3, GL::FLOAT, false, 24, offset);
            gl.vertex_attrib_divisor(loc, 1);
        }
        out.push(LineBuf {
            vao,
            buf,
            segments: (data.len() / 6) as i32,
        });
    }
    gl.bind_vertex_array(None);
    Ok(out)
}

/// GL objects that die with the context and must be rebuilt after a restore.
struct Resources {
    line_pass: LinePass,
    space: SpacePass,
    blit: BlitPass,
    program: WebGlProgram,
    frag: WebGlShader,
    vao: WebGlVertexArrayObject,
    uniforms: Uniforms,
    map: WebGlTexture,
    /// Country-ID raster (R8, one byte per texel, 0 = no country).
    ids: WebGlTexture,
    /// Glacier mask (R8, mipmapped): a 1x1 "no ice" placeholder until the
    /// map is uploaded.
    ice: WebGlTexture,
    /// Satellite imagery: a 1x1 placeholder until the layer's file is decoded.
    imagery: WebGlTexture,
    /// Detail tiles (RGBA8 array) and their page table (RGBA8UI): 1x1
    /// placeholders until the first tile, so the samplers are always complete.
    tiles: WebGlTexture,
    pages: WebGlTexture,
}

impl Resources {
    fn create(gl: &GL) -> Result<Self, JsValue> {
        let vs = compile(gl, GL::VERTEX_SHADER, VERT_SRC)?;
        let fs = compile(gl, GL::FRAGMENT_SHADER, FRAG_SRC)?;
        let program = link(gl, &vs, &fs)?;
        let uniforms = Uniforms::lookup(gl, &program);
        let space = {
            let fs = compile(gl, GL::FRAGMENT_SHADER, SPACE_FRAG_SRC)?;
            let program = link(gl, &vs, &fs)?;
            let su = |name: &str| gl.get_uniform_location(&program, name);
            SpacePass {
                bounds: su("u_bounds"),
                dpr: su("u_dpr"),
                scale: su("u_scale"),
                program,
            }
        };
        let blit = {
            let fs = compile(gl, GL::FRAGMENT_SHADER, BLIT_FRAG_SRC)?;
            let program = link(gl, &vs, &fs)?;
            let bu = |name: &str| gl.get_uniform_location(&program, name);
            BlitPass {
                bounds: bu("u_bounds"),
                src: bu("u_src"),
                res: bu("u_res"),
                program,
            }
        };
        let vao = gl.create_vertex_array().ok_or("failed to create VAO")?;
        let line_pass = LinePass::create(gl)?;

        // 1×1 placeholder until the vector data has been rasterized.
        let map = gl.create_texture().ok_or("failed to create texture")?;
        gl.bind_texture(GL::TEXTURE_2D, Some(&map));
        gl.pixel_storei(GL::UNPACK_ALIGNMENT, 1);
        gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
            GL::TEXTURE_2D,
            0,
            GL::R8 as i32,
            1,
            1,
            0,
            GL::RED,
            GL::UNSIGNED_BYTE,
            Some(&[0]),
        )?;
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MIN_FILTER, GL::NEAREST as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MAG_FILTER, GL::NEAREST as i32);

        let ids = gl.create_texture().ok_or("failed to create texture")?;
        gl.bind_texture(GL::TEXTURE_2D, Some(&ids));
        gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
            GL::TEXTURE_2D,
            0,
            GL::R8 as i32,
            1,
            1,
            0,
            GL::RED,
            GL::UNSIGNED_BYTE,
            Some(&[0]),
        )?;
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MIN_FILTER, GL::NEAREST as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MAG_FILTER, GL::NEAREST as i32);

        let ice = gl.create_texture().ok_or("failed to create texture")?;
        gl.bind_texture(GL::TEXTURE_2D, Some(&ice));
        gl.pixel_storei(GL::UNPACK_ALIGNMENT, 1);
        gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
            GL::TEXTURE_2D,
            0,
            GL::R8 as i32,
            1,
            1,
            0,
            GL::RED,
            GL::UNSIGNED_BYTE,
            Some(&[0]),
        )?;
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MIN_FILTER, GL::NEAREST as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MAG_FILTER, GL::NEAREST as i32);

        let imagery = gl.create_texture().ok_or("failed to create texture")?;
        gl.bind_texture(GL::TEXTURE_2D, Some(&imagery));
        gl.pixel_storei(GL::UNPACK_ALIGNMENT, 1);
        gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
            GL::TEXTURE_2D,
            0,
            GL::RGBA8 as i32,
            1,
            1,
            0,
            GL::RGBA,
            GL::UNSIGNED_BYTE,
            Some(&[0, 0, 0, 255]),
        )?;
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MIN_FILTER, GL::NEAREST as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MAG_FILTER, GL::NEAREST as i32);

        let tiles = gl.create_texture().ok_or("failed to create texture")?;
        gl.bind_texture(GL::TEXTURE_2D_ARRAY, Some(&tiles));
        gl.tex_image_3d_with_opt_u8_array(
            GL::TEXTURE_2D_ARRAY,
            0,
            GL::RGBA8 as i32,
            1,
            1,
            1,
            0,
            GL::RGBA,
            GL::UNSIGNED_BYTE,
            Some(&[0, 0, 0, 255]),
        )?;
        gl.tex_parameteri(
            GL::TEXTURE_2D_ARRAY,
            GL::TEXTURE_MIN_FILTER,
            GL::NEAREST as i32,
        );
        gl.tex_parameteri(
            GL::TEXTURE_2D_ARRAY,
            GL::TEXTURE_MAG_FILTER,
            GL::NEAREST as i32,
        );
        gl.bind_texture(GL::TEXTURE_2D_ARRAY, None);
        let pages = create_page_texture(gl, 1, 1, 1)?;

        Ok(Self {
            line_pass,
            space,
            blit,
            program,
            frag: fs,
            vao,
            uniforms,
            map,
            ids,
            ice,
            imagery,
            tiles,
            pages,
        })
    }
}

/// An empty page table texture (RGBA8UI, `levels` mips, nearest filtering,
/// as integer textures require), all zero: no tile resident.
fn create_page_texture(gl: &GL, w: i32, h: i32, levels: i32) -> Result<WebGlTexture, JsValue> {
    let tex = gl.create_texture().ok_or("failed to create texture")?;
    gl.bind_texture(GL::TEXTURE_2D, Some(&tex));
    gl.tex_storage_2d(GL::TEXTURE_2D, levels, GL::RGBA8UI, w, h);
    gl.tex_parameteri(
        GL::TEXTURE_2D,
        GL::TEXTURE_MIN_FILTER,
        GL::NEAREST_MIPMAP_NEAREST as i32,
    );
    gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MAG_FILTER, GL::NEAREST as i32);
    gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MAX_LEVEL, levels - 1);
    gl.pixel_storei(GL::UNPACK_ALIGNMENT, 1);
    let (mut lw, mut lh) = (w, h);
    for level in 0..levels {
        let zeros = vec![0u8; (lw * lh * 4) as usize];
        gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_u8_array(
            GL::TEXTURE_2D,
            level,
            0,
            0,
            lw,
            lh,
            GL::RGBA_INTEGER,
            GL::UNSIGNED_BYTE,
            Some(&zeros),
        )?;
        lw = (lw / 2).max(1);
        lh = (lh / 2).max(1);
    }
    gl.bind_texture(GL::TEXTURE_2D, None);
    Ok(tex)
}

/// Tracks whether the WebGL context is usable. Browser-free so it can be
/// unit tested natively.
///
/// A context can be lost at any time (GPU reset, backgrounded mobile tab).
/// While lost no GL call may be made. Map data may finish loading while the
/// context is lost; it is then uploaded once the context is restored.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ContextState {
    lost: bool,
    /// The decoded map is held in memory and ready to be rasterized.
    map_loaded: bool,
    /// The country-ID raster is held in memory and ready to be uploaded.
    ids_loaded: bool,
}

impl ContextState {
    pub fn is_lost(&self) -> bool {
        self.lost
    }

    pub fn on_lost(&mut self) {
        self.lost = true;
    }

    /// Returns true if the map must be uploaded again after rebuilding.
    pub fn on_restored(&mut self) -> bool {
        self.lost = false;
        self.map_loaded
    }

    /// Record that the map data is available. Returns true if it can be
    /// uploaded right now, false if that must wait for a restore.
    pub fn on_map_loaded(&mut self) -> bool {
        self.map_loaded = true;
        !self.lost
    }

    /// Like [`Self::on_map_loaded`], for the country-ID raster.
    pub fn on_ids_loaded(&mut self) -> bool {
        self.ids_loaded = true;
        !self.lost
    }

    /// True if the ID raster must be uploaded again after a restore.
    pub fn ids_need_upload(&self) -> bool {
        self.ids_loaded
    }
}

/// Values of the `u_mode` uniform in `globe.frag`.
const MODE_GLOBE: i32 = 0;
const MODE_FLAT: i32 = 1;
const MODE_MORPH: i32 = 2;
const MODE_SPACE: i32 = 3;

/// Which shader path draws this blend: exact per-pixel globe or flat map
/// when settled, the mesh while morphing.
fn blend_mode(blend: &Blend) -> i32 {
    if !blend.is_settled() {
        MODE_MORPH
    } else if blend.shown().is_flat() {
        MODE_FLAT
    } else {
        MODE_GLOBE
    }
}

/// Per-frame projection state shared by the quad, mesh and line passes.
struct FlatFrame {
    /// Central meridian, radians.
    lon0: f32,
    proj_a: i32,
    proj_b: i32,
    /// 0 = all A, 1 = all B.
    mix: f32,
    /// Plane y of the screen-center row, for A and B.
    cy: [f32; 2],
    /// Framebuffer pixels per plane unit.
    flat_px: f32,
}

impl FlatFrame {
    fn new(camera: &Camera, blend: &Blend, w: u32, h: u32) -> Self {
        let (a, b, mix) = if blend.is_settled() {
            let p = blend.shown();
            (p, p, 0.0)
        } else {
            (blend.a, blend.b, blend.t)
        };
        let cy = |p: Projection| {
            if p.is_flat() {
                projection::y_of_lat(p, camera.lat) as f32
            } else {
                0.0
            }
        };
        FlatFrame {
            lon0: camera.lon as f32,
            proj_a: a.shader_index(),
            proj_b: b.shader_index(),
            mix: mix as f32,
            cy: [cy(a), cy(b)],
            flat_px: camera.flat_scale(0.5 * w.min(h) as f64) as f32,
        }
    }

    /// Longitude offsets (radians) of the copies of the world the line pass
    /// draws, and whether to clip each to one world.
    fn line_copies(&self, blend: &Blend, w: u32) -> (Vec<f32>, bool) {
        if blend_mode(blend) != MODE_FLAT {
            return (vec![0.0], false);
        }
        let half_w = 0.5 * w as f64 / (self.flat_px as f64).max(1e-6);
        let (k, clip) = projection::line_wraps(blend.shown(), half_w);
        let shifts = (-k..=k).map(|i| i as f32 * std::f32::consts::TAU).collect();
        (shifts, clip)
    }

    /// Altitude to pick the line level of detail by: a flat map is drawn
    /// smaller than the globe at the same altitude, so it needs the finer
    /// levels sooner (and Mercator more so, as it stretches away from the
    /// equator).
    fn lod_alt(&self, camera: &Camera, blend: &Blend) -> f64 {
        let flat = 1.0 - blend.globe_weight();
        let mut alt = camera.alt / (1.0 - (1.0 - FLAT_ZOOM) * flat);
        if blend.is_settled() && blend.shown() == Projection::Mercator {
            alt *= 0.6;
        }
        alt
    }
}

impl MorphMesh {
    /// Build the mesh and its program (sharing the fragment shader `fs`).
    fn create(gl: &GL, fs: &WebGlShader) -> Result<Self, JsValue> {
        let vs = compile(gl, GL::VERTEX_SHADER, MORPH_VERT_SRC)?;
        let program = link(gl, &vs, fs)?;
        let uniforms = Uniforms::lookup(gl, &program);
        let (verts, indices) = morph_grid();
        let vao = gl.create_vertex_array().ok_or("failed to create VAO")?;
        let vbo = gl.create_buffer().ok_or("failed to create buffer")?;
        let ibo = gl.create_buffer().ok_or("failed to create buffer")?;
        gl.bind_vertex_array(Some(&vao));
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&vbo));
        let v = js_sys::Float32Array::from(verts.as_slice());
        gl.buffer_data_with_array_buffer_view(GL::ARRAY_BUFFER, &v, GL::STATIC_DRAW);
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_with_i32(0, 2, GL::FLOAT, false, 0, 0);
        gl.bind_buffer(GL::ELEMENT_ARRAY_BUFFER, Some(&ibo));
        let i = js_sys::Uint16Array::from(indices.as_slice());
        gl.buffer_data_with_array_buffer_view(GL::ELEMENT_ARRAY_BUFFER, &i, GL::STATIC_DRAW);
        gl.bind_vertex_array(None);
        Ok(MorphMesh {
            vao,
            indices: indices.len() as i32,
            program,
            uniforms,
        })
    }
}

/// Vertices (latitude, longitude relative to the central meridian, radians)
/// and triangle indices of a 1 degree grid from pole to pole and -180 to 180.
/// 361 x 181 = 65 341 vertices, which still fits 16-bit indices.
fn morph_grid() -> (Vec<f32>, Vec<u16>) {
    const COLS: usize = 361;
    const ROWS: usize = 181;
    let mut verts = Vec::with_capacity(COLS * ROWS * 2);
    for r in 0..ROWS {
        let lat = (r as f64 - 90.0).to_radians();
        for c in 0..COLS {
            verts.push(lat as f32);
            verts.push((c as f64 - 180.0).to_radians() as f32);
        }
    }
    let mut indices = Vec::with_capacity((COLS - 1) * (ROWS - 1) * 6);
    for r in 0..ROWS - 1 {
        for c in 0..COLS - 1 {
            let i = (r * COLS + c) as u16;
            let (a, b, d, e) = (i, i + 1, i + COLS as u16, i + COLS as u16 + 1);
            indices.extend_from_slice(&[a, b, d, b, e, d]);
        }
    }
    (verts, indices)
}

pub struct Renderer {
    gl: GL,
    line_pass: LinePass,
    /// Uploaded line geometry (none until the map data has loaded).
    lines: Option<LineGpu>,
    /// Overlay line classes on the GPU (buffers and width), and their
    /// source, kept to upload again after a lost context.
    overlay: Vec<(Vec<LineBuf>, f32)>,
    overlay_src: Vec<LineClass>,
    /// Line-pass render target, resized to the canvas on demand.
    target: Option<LineTarget>,
    /// Same for reduced-resolution frames, kept apart so switching between
    /// the two sizes never reallocates.
    target_lo: Option<LineTarget>,
    /// Reduced-resolution globe render, upscaled by the blit pass.
    color_lo: Option<ColorTarget>,
    space: SpacePass,
    blit: BlitPass,
    program: WebGlProgram,
    /// The shared fragment shader, kept to link the morph program on demand.
    frag: WebGlShader,
    /// Morph mesh, built the first time a morph is drawn.
    morph: Option<MorphMesh>,
    vao: WebGlVertexArrayObject,
    uniforms: Uniforms,
    map: WebGlTexture,
    has_map: bool,
    /// Image layer texture (Satellite or Terrain; placeholder until
    /// uploaded) and the size of the image in it, if any.
    imagery: WebGlTexture,
    imagery_size: Option<(u32, u32)>,
    /// Detail tile array (placeholder until the first tile) and how many
    /// slots it has (0 for the placeholder).
    tiles: WebGlTexture,
    tile_array_slots: u32,
    /// Page table texture and the levels it was allocated for.
    pages: WebGlTexture,
    page_levels: Option<crate::tiles::Levels>,
    /// Levels the shader streams for the shown layer, or `None` for no tiles.
    tile_levels: Option<crate::tiles::Levels>,
    layer: Layer,
    /// World-space direction to the sun, or `None` when the terminator is off.
    sun: Option<[f32; 3]>,
    ctx: ContextState,
    /// Country-ID raster texture (placeholder until uploaded).
    ids: WebGlTexture,
    /// Detail country IDs for a window around a close view, and the window
    /// (see `id_detail`); `None` when there is none.
    id_detail: Option<(WebGlTexture, crate::id_detail::Window)>,
    /// Counts world ID raster uploads, so the detail window knows when its
    /// IDs are stale.
    ids_generation: u32,
    /// Fills never fade at close zoom (deep time: its IDs and land mask
    /// come from the same polygons at the same resolution, so they agree).
    fills_always: bool,
    /// Glacier mask texture (placeholder until the map is uploaded).
    ice: WebGlTexture,
    /// ID of the highlighted country, 0 for none.
    highlight: u8,
    /// Political fill color index per country ID, once the country data has
    /// loaded. Kept on the CPU so it survives context loss. `None` draws plain
    /// land, as before the data arrives.
    country_colors: Option<[f32; 256]>,
    /// Class of each country ID for the shown thematic layer (see
    /// `Countries::theme_classes`), or `None` before the country data loads or
    /// on a layer that is not thematic.
    theme_classes: Option<[f32; 256]>,
    /// A palette that replaces the political colors on the political
    /// layer: `country_colors` then index it (the historical borders by
    /// language family, `history_lang::PALETTE`).
    fill_palette: Option<Vec<[u8; 3]>>,
    /// Texture sizes, chosen once from the device and kept across context loss.
    budget: TextureBudget,
    /// With `?debug=ctxloss`, the `WEBGL_lose_context` extension for the debug
    /// key. It must be fetched while the context is alive: `getExtension`
    /// returns null once it is lost, and the object stays valid for
    /// `restoreContext`.
    lose_ext: Option<web_sys::WebglLoseContext>,
    /// The sky view's pass, built the first time the sky is drawn.
    sky: Option<crate::sky_render::SkyPass>,
    /// Star vertices, kept so a restored context can upload them again.
    stars: Option<std::rc::Rc<Vec<f32>>>,
}

impl Renderer {
    pub fn new(canvas: &HtmlCanvasElement) -> Result<Self, JsValue> {
        let opts = js_sys::Object::new();
        js_sys::Reflect::set(&opts, &"antialias".into(), &false.into())?;
        js_sys::Reflect::set(&opts, &"alpha".into(), &false.into())?;
        js_sys::Reflect::set(&opts, &"depth".into(), &false.into())?;
        // The sky view's survey draws each part of the sky once, from the
        // finest tile there, with the stencil (see sky_render).
        js_sys::Reflect::set(&opts, &"stencil".into(), &true.into())?;
        let gl: GL = canvas
            .get_context_with_context_options("webgl2", &opts)?
            .ok_or("WebGL2 is not supported by this browser")?
            .dyn_into()?;
        let r = Resources::create(&gl)?;
        let forced = web_sys::window()
            .and_then(|w| w.location().search().ok())
            .and_then(|q| parse_tier(&q));
        let budget = choose_budget(&Self::detect_device(&gl), forced);
        let debug_ctxloss = web_sys::window()
            .and_then(|w| w.location().search().ok())
            .is_some_and(|q| parse_debug_ctxloss(&q));
        // Browsers return a plain object with no global constructor, so
        // `dyn_into` (an `instanceof` check) would always fail.
        let lose_ext = debug_ctxloss
            .then(|| gl.get_extension("WEBGL_lose_context").ok().flatten())
            .flatten()
            .map(|o| o.unchecked_into::<web_sys::WebglLoseContext>());
        Ok(Self {
            gl,
            line_pass: r.line_pass,
            lines: None,
            overlay: Vec::new(),
            overlay_src: Vec::new(),
            target: None,
            target_lo: None,
            color_lo: None,
            space: r.space,
            blit: r.blit,
            program: r.program,
            frag: r.frag,
            morph: None,
            vao: r.vao,
            uniforms: r.uniforms,
            map: r.map,
            has_map: false,
            imagery: r.imagery,
            imagery_size: None,
            tiles: r.tiles,
            tile_array_slots: 0,
            pages: r.pages,
            page_levels: None,
            tile_levels: None,
            layer: Layer::default(),
            sun: None,
            ctx: ContextState::default(),
            ids: r.ids,
            id_detail: None,
            ids_generation: 0,
            fills_always: false,
            ice: r.ice,
            highlight: 0,
            country_colors: None,
            theme_classes: None,
            fill_palette: None,
            budget,
            lose_ext,
            sky: None,
            stars: None,
        })
    }

    /// Debug aid for `?debug=ctxloss`: lose the context with
    /// `WEBGL_lose_context`, or restore it if it is already lost. Returns
    /// false (and does nothing) without the flag or the extension.
    pub fn debug_toggle_context_loss(&self) -> bool {
        let Some(ext) = &self.lose_ext else {
            return false;
        };
        if self.gl.is_context_lost() {
            ext.restore_context();
        } else {
            ext.lose_context();
        }
        true
    }

    /// Width of the country-ID raster this device uses. Rasterize the IDs at
    /// this width before calling [`Self::upload_country_ids`].
    pub fn ids_width(&self) -> usize {
        self.budget.ids_width
    }

    /// Width of the map texture this device uses. Pass it to
    /// `Layers::load` so the land mask is rasterized at this size.
    pub fn map_width(&self) -> u32 {
        self.budget.map_width
    }

    /// Width of the satellite imagery this device uses (see [`choose_budget`]).
    pub fn imagery_width(&self) -> u32 {
        self.budget.imagery_width
    }

    /// Whether the satellite imagery is in GPU memory right now.
    pub fn has_imagery(&self) -> bool {
        self.imagery_size.is_some()
    }

    pub fn is_lost(&self) -> bool {
        self.ctx.is_lost()
    }

    /// Number of detail tile slots on this device.
    pub fn tile_capacity(&self) -> usize {
        self.budget.tile_slots as usize
    }

    /// Pyramid level of the image layer picture in GPU memory, if any.
    pub fn imagery_level(&self) -> Option<u8> {
        self.imagery_size.map(|(w, _)| crate::tiles::base_level(w))
    }

    /// Write a decoded tile (`TILE_STORED` square) into slot `slot` of the tile array,
    /// allocating the array on first use. Returns false (doing nothing)
    /// while the context is lost.
    pub fn upload_tile(
        &mut self,
        slot: u16,
        bitmap: &web_sys::ImageBitmap,
    ) -> Result<bool, JsValue> {
        if self.gl.is_context_lost() || self.ctx.is_lost() {
            return Ok(false);
        }
        let t = crate::tiles::TILE_STORED;
        if bitmap.width() != t || bitmap.height() != t {
            return Err(format!(
                "tile is {}x{}, not {t}x{t}",
                bitmap.width(),
                bitmap.height()
            )
            .into());
        }
        if u32::from(slot) >= self.budget.tile_slots {
            return Err(format!("tile slot {slot} out of range").into());
        }
        let gl = &self.gl;
        if self.tile_array_slots == 0 {
            let tex = gl.create_texture().ok_or("failed to create texture")?;
            gl.bind_texture(GL::TEXTURE_2D_ARRAY, Some(&tex));
            gl.tex_storage_3d(
                GL::TEXTURE_2D_ARRAY,
                1,
                GL::RGBA8,
                t as i32,
                t as i32,
                self.budget.tile_slots as i32,
            );
            gl.tex_parameteri(
                GL::TEXTURE_2D_ARRAY,
                GL::TEXTURE_MIN_FILTER,
                GL::LINEAR as i32,
            );
            gl.tex_parameteri(
                GL::TEXTURE_2D_ARRAY,
                GL::TEXTURE_MAG_FILTER,
                GL::LINEAR as i32,
            );
            gl.tex_parameteri(
                GL::TEXTURE_2D_ARRAY,
                GL::TEXTURE_WRAP_S,
                GL::CLAMP_TO_EDGE as i32,
            );
            gl.tex_parameteri(
                GL::TEXTURE_2D_ARRAY,
                GL::TEXTURE_WRAP_T,
                GL::CLAMP_TO_EDGE as i32,
            );
            gl.delete_texture(Some(&self.tiles));
            self.tiles = tex;
            self.tile_array_slots = self.budget.tile_slots;
            web_sys::console::log_1(
                &format!(
                    "tile array: {} slots, {:.1} MB",
                    self.tile_array_slots,
                    tile_bytes(&self.budget) as f64 / 1048576.0
                )
                .into(),
            );
        }
        gl.bind_texture(GL::TEXTURE_2D_ARRAY, Some(&self.tiles));
        gl.pixel_storei(GL::UNPACK_FLIP_Y_WEBGL, 0);
        gl.pixel_storei(GL::UNPACK_PREMULTIPLY_ALPHA_WEBGL, 0);
        let result = gl.tex_sub_image_3d_with_image_bitmap(
            GL::TEXTURE_2D_ARRAY,
            0,
            0,
            0,
            i32::from(slot),
            t as i32,
            t as i32,
            1,
            GL::RGBA,
            GL::UNSIGNED_BYTE,
            bitmap,
        );
        gl.bind_texture(GL::TEXTURE_2D_ARRAY, None);
        result.map(|()| true)
    }

    /// Replace the page table (see `tiles::page_table`; `table[i]` is level
    /// `levels.first + i`) and stream those levels for the shown layer.
    /// `None` turns tiles off. Does nothing while the context is lost.
    pub fn set_tiles(
        &mut self,
        tiles: Option<(crate::tiles::Levels, &[Vec<[u8; 4]>])>,
    ) -> Result<(), JsValue> {
        if self.gl.is_context_lost() || self.ctx.is_lost() {
            return Ok(());
        }
        let Some((levels, table)) = tiles else {
            self.tile_levels = None;
            return Ok(());
        };
        let gl = &self.gl;
        let count = (levels.max - levels.first + 1) as usize;
        if table.len() != count {
            return Err("page table has the wrong number of levels".into());
        }
        let same = self
            .page_levels
            .is_some_and(|p| (p.first, p.max) == (levels.first, levels.max));
        if !same {
            let (w, h) = crate::tiles::grid(levels.max);
            let tex = create_page_texture(gl, w as i32, h as i32, count as i32)?;
            gl.delete_texture(Some(&self.pages));
            self.pages = tex;
            self.page_levels = Some(levels);
        }
        gl.bind_texture(GL::TEXTURE_2D, Some(&self.pages));
        gl.pixel_storei(GL::UNPACK_ALIGNMENT, 1);
        for (i, cells) in table.iter().enumerate() {
            let z = levels.first + i as u8;
            let (w, h) = crate::tiles::grid(z);
            if cells.len() != (w * h) as usize {
                gl.bind_texture(GL::TEXTURE_2D, None);
                return Err(format!("page table level {z} has the wrong size").into());
            }
            gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_u8_array(
                GL::TEXTURE_2D,
                (levels.max - z) as i32,
                0,
                0,
                w as i32,
                h as i32,
                GL::RGBA_INTEGER,
                GL::UNSIGNED_BYTE,
                Some(cells.as_flattened()),
            )?;
        }
        gl.bind_texture(GL::TEXTURE_2D, None);
        self.tile_levels = Some(levels);
        Ok(())
    }

    /// Upload a decoded image layer picture as an RGBA8 texture with mipmaps,
    /// sized from the bitmap. It replaces the previous picture: an image of
    /// the same size is written into the existing texture, so switching
    /// between image layers never holds two of them in GPU memory. While the
    /// context is lost nothing is done (the caller decodes and uploads again
    /// after the restore).
    pub fn upload_imagery(&mut self, bitmap: &web_sys::ImageBitmap) -> Result<(), JsValue> {
        if self.gl.is_context_lost() || self.ctx.is_lost() {
            return Ok(());
        }
        let gl = &self.gl;
        let (w, h) = (bitmap.width(), bitmap.height());
        let max = gl
            .get_parameter(GL::MAX_TEXTURE_SIZE)
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(4096.0) as u32;
        if w == 0 || h == 0 || w > max {
            return Err(format!("image {w}x{h} does not fit this GPU").into());
        }
        let reuse = self.imagery_size == Some((w, h));
        let tex = if reuse {
            self.imagery.clone()
        } else {
            gl.create_texture().ok_or("failed to create texture")?
        };
        gl.bind_texture(GL::TEXTURE_2D, Some(&tex));
        if !reuse {
            gl.tex_storage_2d(
                GL::TEXTURE_2D,
                crate::imagery::mip_levels(w, h),
                GL::RGBA8,
                w as i32,
                h as i32,
            );
        }
        gl.pixel_storei(GL::UNPACK_FLIP_Y_WEBGL, 0);
        gl.pixel_storei(GL::UNPACK_PREMULTIPLY_ALPHA_WEBGL, 0);
        if let Err(e) = gl.tex_sub_image_2d_with_u32_and_u32_and_image_bitmap(
            GL::TEXTURE_2D,
            0,
            0,
            0,
            GL::RGBA,
            GL::UNSIGNED_BYTE,
            bitmap,
        ) {
            if reuse {
                // Part of the old picture may be overwritten: show none.
                self.imagery_size = None;
            } else {
                gl.delete_texture(Some(&tex));
            }
            return Err(e);
        }
        gl.generate_mipmap(GL::TEXTURE_2D);
        gl.tex_parameteri(
            GL::TEXTURE_2D,
            GL::TEXTURE_MIN_FILTER,
            GL::LINEAR_MIPMAP_LINEAR as i32,
        );
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MAG_FILTER, GL::LINEAR as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_S, GL::REPEAT as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_T, GL::CLAMP_TO_EDGE as i32);
        self.set_anisotropy();
        if !reuse {
            self.gl.delete_texture(Some(&self.imagery));
            self.imagery = tex;
        }
        self.imagery_size = Some((w, h));
        web_sys::console::log_1(
            &format!(
                "image layer texture {w}x{h}: {:.1} MB",
                imagery_bytes(&TextureBudget {
                    imagery_width: w,
                    ..self.budget
                }) as f64
                    / 1048576.0
            )
            .into(),
        );
        Ok(())
    }

    /// Anisotropic filtering on the bound texture, up to 8x where available.
    fn set_anisotropy(&self) {
        let gl = &self.gl;
        if gl
            .get_extension("EXT_texture_filter_anisotropic")
            .ok()
            .flatten()
            .is_some()
        {
            let max = gl
                .get_parameter(MAX_TEXTURE_MAX_ANISOTROPY_EXT)
                .ok()
                .and_then(|v| v.as_f64())
                .unwrap_or(1.0);
            gl.tex_parameterf(
                GL::TEXTURE_2D,
                TEXTURE_MAX_ANISOTROPY_EXT,
                max.min(8.0) as f32,
            );
        }
    }

    /// The context was lost: stop issuing GL calls until it is restored.
    pub fn context_lost(&mut self) {
        self.ctx.on_lost();
    }

    /// Draw the sky view instead of the Earth.
    pub fn draw_sky(&mut self, frame: &crate::sky_render::SkyFrame) -> Result<(), JsValue> {
        if self.ctx.is_lost() {
            return Ok(());
        }
        if self.sky.is_none() {
            self.sky = Some(crate::sky_render::SkyPass::create(&self.gl)?);
        }
        if let Some(pass) = &mut self.sky {
            if let (false, Some(stars)) = (pass.has_stars(), &self.stars) {
                pass.upload_stars(&self.gl, stars)?;
            }
            pass.draw(&self.gl, frame);
        }
        Ok(())
    }

    /// Whether the sky view is waiting for the Milky Way image (its pass
    /// exists without it, e.g. after a context restore).
    /// One solar system frame: the sky pass in space (stars and Milky Way,
    /// no ground), then the bodies over it.
    pub fn draw_solar(
        &mut self,
        frame: &crate::sky_render::SkyFrame,
        bodies_frame: &crate::solar_render::BodyFrame,
        bodies: &[crate::solar_scene::Drawn],
    ) -> Result<(), JsValue> {
        self.draw_sky(frame)?;
        if let (false, Some(pass)) = (self.ctx.is_lost(), &mut self.sky) {
            pass.bodies.draw(&self.gl, bodies_frame, bodies);
        }
        Ok(())
    }

    /// Whether a body's surface map is on the GPU.
    pub fn solar_has_map(&self, body: crate::solar::Body) -> bool {
        self.sky.as_ref().is_some_and(|p| p.bodies.has_map(body))
    }

    pub fn upload_solar_map(
        &mut self,
        body: crate::solar::Body,
        bitmap: &web_sys::ImageBitmap,
    ) -> Result<(), JsValue> {
        if self.ctx.is_lost() {
            return Ok(());
        }
        match &mut self.sky {
            Some(pass) => pass.bodies.upload_map(&self.gl, body, bitmap),
            None => Ok(()),
        }
    }

    pub fn sky_wants_milky_way(&self) -> bool {
        self.sky.as_ref().is_some_and(|p| !p.has_milky_way()) && !self.ctx.is_lost()
    }

    fn sky_pass(&mut self) -> Result<Option<&mut crate::sky_render::SkyPass>, JsValue> {
        if self.ctx.is_lost() {
            return Ok(None);
        }
        if self.sky.is_none() {
            self.sky = Some(crate::sky_render::SkyPass::create(&self.gl)?);
        }
        Ok(self.sky.as_mut())
    }

    /// Whether the survey's Allsky atlas is on the GPU.
    pub fn survey_has_allsky(&self) -> bool {
        self.sky.as_ref().is_some_and(|p| p.has_allsky())
    }

    pub fn survey_upload_allsky(&mut self, bitmap: &web_sys::ImageBitmap) -> Result<(), JsValue> {
        let gl = self.gl.clone();
        match self.sky_pass()? {
            Some(p) => p.upload_allsky(&gl, bitmap),
            None => Ok(()),
        }
    }

    pub fn survey_upload_tile(
        &mut self,
        tile: crate::healpix::Tile,
        bitmap: &web_sys::ImageBitmap,
    ) -> Result<(), JsValue> {
        let gl = self.gl.clone();
        match self.sky_pass()? {
            Some(p) => p.upload_survey_tile(&gl, tile, bitmap),
            None => Ok(()),
        }
    }

    pub fn survey_drop_tile(&mut self, tile: crate::healpix::Tile) {
        if let Some(p) = &mut self.sky {
            p.drop_survey_tile(&self.gl, tile);
        }
    }

    /// Upload the sky view's Milky Way image.
    pub fn upload_milky_way(&mut self, bitmap: &web_sys::ImageBitmap) -> Result<(), JsValue> {
        if self.ctx.is_lost() {
            return Ok(());
        }
        if self.sky.is_none() {
            self.sky = Some(crate::sky_render::SkyPass::create(&self.gl)?);
        }
        match &mut self.sky {
            Some(pass) => pass.upload_milky_way(&self.gl, bitmap),
            None => Ok(()),
        }
    }

    /// Star vertices for the sky view (`stars::vertices`), uploaded at the
    /// next sky frame.
    pub fn set_stars(&mut self, data: std::rc::Rc<Vec<f32>>) {
        self.stars = Some(data);
        // The next sky frame uploads them; the pass and its other
        // resources (the Milky Way) stay.
        if let Some(pass) = &mut self.sky {
            pass.clear_stars(&self.gl);
        }
    }

    /// The context came back: rebuild every GL object and, if the map data
    /// is already in memory, upload it again without refetching. The layer
    /// and camera live outside GL, so the view is unchanged.
    pub fn context_restored(
        &mut self,
        layers: Option<&Layers>,
        ids: Option<&[u8]>,
    ) -> Result<(), JsValue> {
        let upload = self.ctx.on_restored();
        let r = Resources::create(&self.gl)?;
        self.program = r.program;
        self.line_pass = r.line_pass;
        self.space = r.space;
        self.blit = r.blit;
        self.frag = r.frag;
        self.morph = None; // rebuilt on demand
        self.sky = None;
        self.vao = r.vao;
        self.uniforms = r.uniforms;
        self.map = r.map;
        self.ids = r.ids;
        self.id_detail = None; // made again by the next frames
        self.ids_generation = self.ids_generation.wrapping_add(1);
        self.ice = r.ice;
        self.imagery = r.imagery;
        // The caller decodes the imagery again from its encoded bytes.
        self.imagery_size = None;
        // Tiles are fetched again as the next frames want them.
        self.tiles = r.tiles;
        self.tile_array_slots = 0;
        self.pages = r.pages;
        self.page_levels = None;
        self.tile_levels = None;
        self.has_map = false;
        // Buffers and the render target died with the old context.
        self.lines = None;
        self.overlay.clear();
        let overlay = std::mem::take(&mut self.overlay_src);
        self.set_line_classes(&overlay)?;
        self.target = None;
        self.target_lo = None;
        self.color_lo = None;
        if let (Some(ids), true) = (ids, self.ctx.ids_need_upload()) {
            self.upload_country_ids(ids, self.budget.ids_width)?;
        }
        match layers {
            Some(l) if upload => self.upload_map(l),
            _ => Ok(()),
        }
    }

    fn detect_device(gl: &GL) -> DeviceInfo {
        let max_texture_size = gl
            .get_parameter(GL::MAX_TEXTURE_SIZE)
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(4096.0) as u32;
        let window = web_sys::window();
        let device_memory_gb = window.as_ref().and_then(|w| {
            js_sys::Reflect::get(&w.navigator(), &"deviceMemory".into())
                .ok()?
                .as_f64()
        });
        let coarse_pointer = window
            .and_then(|w| w.match_media("(pointer: coarse)").ok().flatten())
            .is_some_and(|m| m.matches());
        DeviceInfo {
            max_texture_size,
            device_memory_gb,
            coarse_pointer,
        }
    }

    /// Rasterize the land fill into a mipmapped equirectangular texture whose
    /// width comes from [`choose_budget`], and upload the vector lines.
    ///
    /// The map is drawn as two square halves so no single canvas exceeds the
    /// 16.7 MP limit some mobile browsers enforce.
    ///
    /// If the context is currently lost the upload is deferred until it is
    /// restored.
    pub fn upload_map(&mut self, layers: &Layers) -> Result<(), JsValue> {
        if !self.ctx.on_map_loaded() || self.gl.is_context_lost() {
            return Ok(());
        }
        let gl = &self.gl;
        let width = self.budget.map_width;
        let height = width / 2;
        let (map_bytes, ids_bytes) = budget_bytes(&self.budget);
        web_sys::console::log_1(
            &format!(
                "map texture {width}x{height}, ids {w}x{}, ice {}x{}: {:.1} MB",
                self.budget.ids_width / 2,
                self.budget.ice_width,
                self.budget.ice_width / 2,
                (map_bytes + ids_bytes + ice_bytes(&self.budget)) as f64 / 1048576.0,
                w = self.budget.ids_width,
            )
            .into(),
        );
        let levels = 32 - width.leading_zeros() as i32; // log2(width) + 1

        let tex = gl.create_texture().ok_or("failed to create texture")?;
        gl.bind_texture(GL::TEXTURE_2D, Some(&tex));
        gl.tex_storage_2d(GL::TEXTURE_2D, levels, GL::R8, width as i32, height as i32);
        gl.pixel_storei(GL::UNPACK_COLORSPACE_CONVERSION_WEBGL, GL::NONE as i32);
        gl.pixel_storei(GL::UNPACK_PREMULTIPLY_ALPHA_WEBGL, 0);
        layers.fill_texture(gl, width, height)?;
        gl.generate_mipmap(GL::TEXTURE_2D);
        gl.tex_parameteri(
            GL::TEXTURE_2D,
            GL::TEXTURE_MIN_FILTER,
            GL::LINEAR_MIPMAP_LINEAR as i32,
        );
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MAG_FILTER, GL::LINEAR as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_S, GL::REPEAT as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_T, GL::CLAMP_TO_EDGE as i32);
        self.set_anisotropy();

        // The glacier mask: half the map width, same sampling as the map.
        let gl = &self.gl;
        let (iw, ih) = (self.budget.ice_width, self.budget.ice_width / 2);
        let ice = gl.create_texture().ok_or("failed to create texture")?;
        gl.bind_texture(GL::TEXTURE_2D, Some(&ice));
        gl.tex_storage_2d(
            GL::TEXTURE_2D,
            32 - iw.leading_zeros() as i32,
            GL::R8,
            iw as i32,
            ih as i32,
        );
        layers.fill_ice_texture(gl, iw, ih)?;
        gl.generate_mipmap(GL::TEXTURE_2D);
        gl.tex_parameteri(
            GL::TEXTURE_2D,
            GL::TEXTURE_MIN_FILTER,
            GL::LINEAR_MIPMAP_LINEAR as i32,
        );
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MAG_FILTER, GL::LINEAR as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_S, GL::REPEAT as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_T, GL::CLAMP_TO_EDGE as i32);

        let gl = &self.gl;
        gl.delete_texture(Some(&self.map));
        gl.delete_texture(Some(&self.ice));
        self.map = tex;
        self.ice = ice;
        self.has_map = true;
        self.upload_lines(layers.lines())
    }

    /// Upload coastline and border geometry, replacing any earlier upload.
    fn upload_lines(&mut self, set: &LineSet) -> Result<(), JsValue> {
        let gl = &self.gl;
        let gpu = LineGpu {
            coast: upload_levels(gl, &self.line_pass, &set.coast)?,
            borders: upload_levels(gl, &self.line_pass, &set.borders)?,
        };
        if let Some(old) = self.lines.replace(gpu) {
            for b in old.coast.iter().chain(&old.borders) {
                gl.delete_vertex_array(Some(&b.vao));
                gl.delete_buffer(Some(&b.buf));
            }
        }
        Ok(())
    }

    /// Replace only the border lines (the historical borders, or the modern
    /// ones back), keeping the coastlines. No-op before the map data.
    pub fn set_border_lines(&mut self, borders: &crate::lines::LineLevels) -> Result<(), JsValue> {
        if self.ctx.is_lost() {
            return Ok(());
        }
        let Some(gpu) = &mut self.lines else {
            return Ok(());
        };
        let fresh = upload_levels(&self.gl, &self.line_pass, borders)?;
        for b in std::mem::replace(&mut gpu.borders, fresh) {
            self.gl.delete_vertex_array(Some(&b.vao));
            self.gl.delete_buffer(Some(&b.buf));
        }
        Ok(())
    }

    /// Replace the overlay lines (at most [`MAX_LINE_CLASSES`] classes; the
    /// rest are dropped). An empty list removes them.
    pub fn set_line_classes(&mut self, classes: &[LineClass]) -> Result<(), JsValue> {
        for (bufs, _) in self.overlay.drain(..) {
            for b in bufs {
                self.gl.delete_vertex_array(Some(&b.vao));
                self.gl.delete_buffer(Some(&b.buf));
            }
        }
        let classes = &classes[..classes.len().min(MAX_LINE_CLASSES)];
        self.overlay_src = classes.to_vec();
        if self.ctx.is_lost() {
            return Ok(()); // uploaded by context_restored
        }
        for c in classes {
            let bufs = upload_levels(&self.gl, &self.line_pass, &c.levels)?;
            self.overlay.push((bufs, c.width));
        }
        Ok(())
    }

    /// The colors of the overlay line classes, for `u_lineColors`.
    fn line_class_colors(&self) -> [f32; 3 * MAX_LINE_CLASSES] {
        let mut out = [0.0; 3 * MAX_LINE_CLASSES];
        for (i, c) in self.overlay_src.iter().enumerate() {
            for k in 0..3 {
                out[3 * i + k] = f32::from(c.color[k]) / 255.0;
            }
        }
        out
    }

    /// Replace only the coastlines (deep time's, or the modern ones back).
    pub fn set_coast_lines(&mut self, coast: &crate::lines::LineLevels) -> Result<(), JsValue> {
        if self.ctx.is_lost() {
            return Ok(());
        }
        let Some(gpu) = &mut self.lines else {
            return Ok(());
        };
        let fresh = upload_levels(&self.gl, &self.line_pass, coast)?;
        for b in std::mem::replace(&mut gpu.coast, fresh) {
            self.gl.delete_vertex_array(Some(&b.vao));
            self.gl.delete_buffer(Some(&b.buf));
        }
        Ok(())
    }

    /// Replace the land mask with `pixels` (R8, `width x width/2`, 255 for
    /// land) and drop the glacier mask: the deep time view's continents.
    /// `upload_map` puts the modern ones back. No-op before the map data.
    pub fn upload_land_mask(&mut self, pixels: &[u8], width: usize) -> Result<(), JsValue> {
        if self.ctx.is_lost() || !self.has_map {
            return Ok(());
        }
        let gl = &self.gl;
        let height = width / 2;
        let levels = 32 - (width as u32).leading_zeros() as i32;
        let tex = gl.create_texture().ok_or("failed to create texture")?;
        gl.bind_texture(GL::TEXTURE_2D, Some(&tex));
        gl.tex_storage_2d(GL::TEXTURE_2D, levels, GL::R8, width as i32, height as i32);
        gl.pixel_storei(GL::UNPACK_ALIGNMENT, 1);
        gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_u8_array(
            GL::TEXTURE_2D,
            0,
            0,
            0,
            width as i32,
            height as i32,
            GL::RED,
            GL::UNSIGNED_BYTE,
            Some(pixels),
        )?;
        gl.generate_mipmap(GL::TEXTURE_2D);
        gl.tex_parameteri(
            GL::TEXTURE_2D,
            GL::TEXTURE_MIN_FILTER,
            GL::LINEAR_MIPMAP_LINEAR as i32,
        );
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MAG_FILTER, GL::LINEAR as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_S, GL::REPEAT as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_T, GL::CLAMP_TO_EDGE as i32);
        // No ice in deep time: a 1x1 empty mask.
        let ice = gl.create_texture().ok_or("failed to create texture")?;
        gl.bind_texture(GL::TEXTURE_2D, Some(&ice));
        gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
            GL::TEXTURE_2D,
            0,
            GL::R8 as i32,
            1,
            1,
            0,
            GL::RED,
            GL::UNSIGNED_BYTE,
            Some(&[0]),
        )?;
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MIN_FILTER, GL::NEAREST as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MAG_FILTER, GL::NEAREST as i32);
        gl.delete_texture(Some(&self.map));
        gl.delete_texture(Some(&self.ice));
        self.map = tex;
        self.ice = ice;
        Ok(())
    }

    /// Make sure the line target matches the canvas size.
    fn ensure_target(&mut self, w: i32, h: i32) -> Result<(), JsValue> {
        ensure_line_target(&self.gl, &mut self.target, w, h)
    }

    /// Make sure the scaled color target (and its line target) exist at this size.
    fn ensure_scaled(&mut self, w: i32, h: i32) -> Result<(), JsValue> {
        ensure_line_target(&self.gl, &mut self.target_lo, w, h)?;
        if self.color_lo.as_ref().is_some_and(|t| t.w == w && t.h == h) {
            return Ok(());
        }
        let gl = &self.gl;
        if let Some(old) = self.color_lo.take() {
            gl.delete_framebuffer(Some(&old.fbo));
            gl.delete_texture(Some(&old.tex));
        }
        let tex = gl.create_texture().ok_or("failed to create texture")?;
        gl.bind_texture(GL::TEXTURE_2D, Some(&tex));
        gl.tex_storage_2d(GL::TEXTURE_2D, 1, GL::RGBA8, w, h);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MIN_FILTER, GL::LINEAR as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MAG_FILTER, GL::LINEAR as i32);
        let fbo = gl
            .create_framebuffer()
            .ok_or("failed to create framebuffer")?;
        gl.bind_framebuffer(GL::FRAMEBUFFER, Some(&fbo));
        gl.framebuffer_texture_2d(
            GL::FRAMEBUFFER,
            GL::COLOR_ATTACHMENT0,
            GL::TEXTURE_2D,
            Some(&tex),
            0,
        );
        gl.bind_framebuffer(GL::FRAMEBUFFER, None);
        self.color_lo = Some(ColorTarget { fbo, tex, w, h });
        Ok(())
    }

    /// Render coastlines (R) and borders (G) into the line target.
    fn draw_lines(
        &self,
        target: &LineTarget,
        camera: &Camera,
        blend: &Blend,
        w: u32,
        h: u32,
        dpr: f64,
    ) {
        let Some(gpu) = &self.lines else {
            return;
        };
        let gl = &self.gl;
        let u = &self.line_pass.uniforms;
        let frame = FlatFrame::new(camera, blend, w, h);
        gl.bind_framebuffer(GL::FRAMEBUFFER, Some(&target.fbo));
        gl.viewport(0, 0, w as i32, h as i32);
        gl.clear_color(0.0, 0.0, 0.0, 0.0);
        gl.clear(GL::COLOR_BUFFER_BIT);
        gl.use_program(Some(&self.line_pass.program));
        gl.uniform2f(u.res.as_ref(), w as f32, h as f32);
        gl.uniform1f(u.dist.as_ref(), camera.dist() as f32);
        gl.uniform1f(u.tan_half_fov.as_ref(), TAN_HALF_FOV as f32);
        gl.uniform_matrix3fv_with_f32_array(u.rot.as_ref(), false, &camera.rotation());
        gl.uniform1f(u.lon0.as_ref(), frame.lon0);
        gl.uniform1i(u.proj_a.as_ref(), frame.proj_a);
        gl.uniform1i(u.proj_b.as_ref(), frame.proj_b);
        gl.uniform1f(u.blend_mix.as_ref(), frame.mix);
        gl.uniform2f(u.cy_ab.as_ref(), frame.cy[0], frame.cy[1]);
        gl.uniform1f(u.flat_px.as_ref(), frame.flat_px);
        // Copies of the world to draw on a flat map: see `line_wraps`.
        let (shifts, clip) = frame.line_copies(blend, w);
        gl.uniform1f(u.clip.as_ref(), if clip { 1.0 } else { 0.0 });
        gl.enable(GL::BLEND);
        gl.blend_equation(GL::MAX);
        let level = lod_for(frame.lod_alt(camera, blend), w.min(h) as f64, TAN_HALF_FOV);
        let dpr = dpr as f32;
        let fixed = [
            ([true, false, false, false], COAST_WIDTH, &gpu.coast, 0),
            ([false, true, false, false], BORDER_WIDTH, &gpu.borders, 0),
        ];
        // Overlay lines: coverage in B, the class (1-based) in A. With MAX
        // blending the higher class wins where two cross.
        let overlay = self
            .overlay
            .iter()
            .enumerate()
            .map(|(i, (bufs, w))| ([false, false, true, true], *w, bufs, i + 1));
        for (mask, width, bufs, class) in fixed.into_iter().chain(overlay) {
            let Some(b) = bufs.get(level.min(bufs.len().saturating_sub(1))) else {
                continue;
            };
            gl.color_mask(mask[0], mask[1], mask[2], mask[3]);
            gl.uniform1f(u.width.as_ref(), width * dpr);
            gl.uniform1f(u.strength.as_ref(), 1.0);
            gl.uniform1f(u.class.as_ref(), class as f32 / 255.0);
            gl.bind_vertex_array(Some(&b.vao));
            for shift in &shifts {
                gl.uniform1f(u.shift.as_ref(), *shift);
                gl.draw_arrays_instanced(GL::TRIANGLE_STRIP, 0, 4, b.segments);
            }
        }
        gl.color_mask(true, true, true, true);
        gl.disable(GL::BLEND);
        gl.bind_framebuffer(GL::FRAMEBUFFER, None);
    }

    /// Upload the country-ID raster (`width × width/2`, row 0 at the north).
    /// It is fetched with `texelFetch`, so it has no mipmaps or filtering
    /// (2 MB at 2048 wide, 8 MB at 4096). While the context is lost the upload is deferred
    /// until `context_restored`, which is given the raster again.
    pub fn upload_country_ids(&mut self, ids: &[u8], width: usize) -> Result<(), JsValue> {
        if !self.ctx.on_ids_loaded() || self.gl.is_context_lost() {
            return Ok(());
        }
        let gl = &self.gl;
        let tex = gl.create_texture().ok_or("failed to create texture")?;
        gl.bind_texture(GL::TEXTURE_2D, Some(&tex));
        gl.pixel_storei(GL::UNPACK_ALIGNMENT, 1);
        gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
            GL::TEXTURE_2D,
            0,
            GL::R8 as i32,
            width as i32,
            (width / 2) as i32,
            0,
            GL::RED,
            GL::UNSIGNED_BYTE,
            Some(ids),
        )?;
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MIN_FILTER, GL::NEAREST as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MAG_FILTER, GL::NEAREST as i32);
        gl.delete_texture(Some(&self.ids));
        self.ids = tex;
        // The detail window showed the old IDs.
        self.clear_id_detail();
        self.ids_generation = self.ids_generation.wrapping_add(1);
        Ok(())
    }

    /// Upload detail country IDs (`win.w x win.h`, row 0 at the north) for
    /// the window `win`; they replace the world raster's inside it.
    pub fn upload_id_detail(
        &mut self,
        win: crate::id_detail::Window,
        ids: &[u8],
    ) -> Result<(), JsValue> {
        if self.gl.is_context_lost() || ids.len() != win.w * win.h {
            return Ok(());
        }
        let gl = &self.gl;
        let tex = match self.id_detail.take() {
            Some((t, _)) => t,
            None => gl.create_texture().ok_or("failed to create texture")?,
        };
        gl.bind_texture(GL::TEXTURE_2D, Some(&tex));
        gl.pixel_storei(GL::UNPACK_ALIGNMENT, 1);
        gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
            GL::TEXTURE_2D,
            0,
            GL::R8 as i32,
            win.w as i32,
            win.h as i32,
            0,
            GL::RED,
            GL::UNSIGNED_BYTE,
            Some(ids),
        )?;
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MIN_FILTER, GL::NEAREST as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MAG_FILTER, GL::NEAREST as i32);
        self.id_detail = Some((tex, win));
        Ok(())
    }

    /// Drop the detail IDs (the world raster changed, or the view no longer
    /// needs them). Frees the texture.
    pub fn clear_id_detail(&mut self) {
        if let Some((t, _)) = self.id_detail.take() {
            self.gl.delete_texture(Some(&t));
        }
    }

    pub fn ids_generation(&self) -> u32 {
        self.ids_generation
    }

    /// The detail window on the GPU, if any.
    pub fn id_detail(&self) -> Option<&crate::id_detail::Window> {
        self.id_detail.as_ref().map(|(_, w)| w)
    }

    pub fn set_fills_always(&mut self, on: bool) {
        self.fills_always = on;
    }

    /// Highlight the country with this ID (0 for none). Returns true if the
    /// highlight changed, so the caller knows a redraw is needed.
    pub fn set_highlight(&mut self, id: u8) -> bool {
        if self.ctx.is_lost() {
            return false;
        }
        let changed = self.highlight != id;
        self.highlight = id;
        changed
    }

    /// Per-ID political color indexes (see `Countries::id_colors`). Call this
    /// together with [`Self::upload_country_ids`]: the fills need both.
    pub fn set_country_colors(&mut self, colors: &[u8; 256]) {
        self.country_colors = Some(colors.map(f32::from));
    }

    /// Replace the political colors with `palette` (at most
    /// `THEME_SLOTS` colors), indexed by `set_country_colors`; `None` goes
    /// back to the political palette.
    pub fn set_fill_palette(&mut self, palette: Option<&[[u8; 3]]>) {
        self.fill_palette = palette.map(|p| p[..p.len().min(THEME_SLOTS)].to_vec());
    }

    /// Per-ID classes for the thematic layer being shown (see
    /// `Countries::theme_classes`); `None` when the layer has no theme.
    pub fn set_theme_classes(&mut self, classes: Option<&[u8; 256]>) {
        self.theme_classes = classes.map(|c| c.map(f32::from));
    }

    pub fn set_layer(&mut self, layer: Layer) {
        self.layer = layer;
    }

    pub fn set_sun(&mut self, sun: Option<[f32; 3]>) {
        self.sun = sun;
    }

    /// Draw the map: the globe, a flat projection or a morph between them,
    /// as `blend` says. `scale` below 1 shades it at that fraction of the
    /// canvas resolution into an offscreen target and upscales it; the line
    /// target is scaled the same way so `globe.frag` still reads it
    /// one-to-one with `texelFetch`.
    pub fn draw(
        &mut self,
        camera: &Camera,
        blend: Blend,
        width_px: u32,
        height_px: u32,
        dpr: f64,
        scale: f64,
    ) {
        if self.ctx.is_lost() {
            return;
        }
        let (rw, rh) = scaled_size(width_px, height_px, scale);
        let mut scaled = (rw, rh) != (width_px, height_px);
        if scaled && self.ensure_scaled(rw as i32, rh as i32).is_err() {
            scaled = false; // fall back to full resolution
        }
        let (rw, rh) = if scaled {
            (rw, rh)
        } else {
            (width_px, height_px)
        };
        let s = rw as f64 / width_px.max(1) as f64;
        let mode = blend_mode(&blend);
        if mode == MODE_MORPH && self.morph.is_none() {
            match MorphMesh::create(&self.gl, &self.frag) {
                Ok(m) => self.morph = Some(m),
                Err(e) => web_sys::console::error_1(&e),
            }
        }
        let mut have_lines = false;
        if self.lines.is_some() {
            if scaled {
                have_lines = true;
                if let Some(t) = &self.target_lo {
                    self.draw_lines(t, camera, &blend, rw, rh, dpr * s);
                }
            } else if self
                .ensure_target(width_px as i32, height_px as i32)
                .is_ok()
            {
                have_lines = true;
                if let Some(t) = &self.target {
                    self.draw_lines(t, camera, &blend, rw, rh, dpr);
                }
            }
        }
        let gl = &self.gl;
        gl.bind_vertex_array(Some(&self.vao));
        // Only the ray-traced globe leaves most of the screen empty.
        let bounds = |w: f64, h: f64| {
            if mode == MODE_GLOBE {
                camera.globe_bounds(w, h).map(|v| v as f32)
            } else {
                FULL_SCREEN
            }
        };
        let b = bounds(rw as f64, rh as f64);
        match (&self.color_lo, scaled) {
            (Some(c), true) => {
                gl.bind_framebuffer(GL::FRAMEBUFFER, Some(&c.fbo));
                gl.viewport(0, 0, rw as i32, rh as i32);
                // Texels the upscaler may touch outside the globe quad.
                gl.clear_color(SPACE_COLOR[0], SPACE_COLOR[1], SPACE_COLOR[2], 1.0);
                gl.clear(GL::COLOR_BUFFER_BIT);
            }
            _ => {
                gl.bind_framebuffer(GL::FRAMEBUFFER, None);
                gl.viewport(0, 0, width_px as i32, height_px as i32);
                self.draw_space(b, dpr);
            }
        }
        let frame = FlatFrame::new(camera, &blend, rw, rh);
        let line_target = if scaled {
            &self.target_lo
        } else {
            &self.target
        };
        let lines_tex = line_target.as_ref().filter(|_| have_lines).map(|t| &t.tex);
        // The quad program: the globe, a flat map, or (morph) the space
        // behind the mesh.
        let u = &self.uniforms;
        gl.use_program(Some(&self.program));
        self.set_frame_uniforms(
            u,
            camera,
            &frame,
            (rw, rh),
            dpr,
            s,
            lines_tex,
            if mode == MODE_MORPH { MODE_SPACE } else { mode },
        );
        gl.uniform4f(u.bounds.as_ref(), b[0], b[1], b[2], b[3]);
        gl.draw_arrays(GL::TRIANGLE_STRIP, 0, 4);

        if let (MODE_MORPH, Some(m)) = (mode, &self.morph) {
            gl.use_program(Some(&m.program));
            self.set_frame_uniforms(
                &m.uniforms,
                camera,
                &frame,
                (rw, rh),
                dpr,
                s,
                lines_tex,
                MODE_MORPH,
            );
            gl.uniform1i(m.uniforms.proj_a.as_ref(), frame.proj_a);
            gl.uniform1i(m.uniforms.proj_b.as_ref(), frame.proj_b);
            gl.uniform1f(m.uniforms.blend_mix.as_ref(), frame.mix);
            gl.uniform2f(m.uniforms.cy_ab.as_ref(), frame.cy[0], frame.cy[1]);
            gl.uniform1f(m.uniforms.globe.as_ref(), blend.globe_weight() as f32);
            gl.enable(GL::BLEND);
            gl.blend_func(GL::SRC_ALPHA, GL::ONE_MINUS_SRC_ALPHA);
            gl.bind_vertex_array(Some(&m.vao));
            gl.draw_elements_with_i32(GL::TRIANGLES, m.indices, GL::UNSIGNED_SHORT, 0);
            gl.disable(GL::BLEND);
            gl.bind_vertex_array(Some(&self.vao));
        }

        if let (Some(c), true) = (&self.color_lo, scaled) {
            gl.bind_framebuffer(GL::FRAMEBUFFER, None);
            gl.viewport(0, 0, width_px as i32, height_px as i32);
            let full = bounds(width_px as f64, height_px as f64);
            self.draw_space(full, dpr);
            let bl = &self.blit;
            gl.use_program(Some(&bl.program));
            gl.uniform4f(bl.bounds.as_ref(), full[0], full[1], full[2], full[3]);
            gl.uniform2f(bl.res.as_ref(), width_px as f32, height_px as f32);
            gl.active_texture(GL::TEXTURE0);
            gl.bind_texture(GL::TEXTURE_2D, Some(&c.tex));
            gl.uniform1i(bl.src.as_ref(), 0);
            gl.draw_arrays(GL::TRIANGLE_STRIP, 0, 4);
        }
    }

    /// Uniforms shared by the quad and mesh programs, plus the textures.
    #[allow(clippy::too_many_arguments)]
    fn set_frame_uniforms(
        &self,
        u: &Uniforms,
        camera: &Camera,
        frame: &FlatFrame,
        (rw, rh): (u32, u32),
        dpr: f64,
        s: f64,
        lines_tex: Option<&WebGlTexture>,
        mode: i32,
    ) {
        let gl = &self.gl;
        gl.uniform1f(u.scale.as_ref(), s as f32);
        gl.uniform2f(u.res.as_ref(), rw as f32, rh as f32);
        gl.uniform1f(u.dist.as_ref(), camera.dist() as f32);
        gl.uniform1f(u.tan_half_fov.as_ref(), TAN_HALF_FOV as f32);
        gl.uniform_matrix3fv_with_f32_array(u.rot.as_ref(), false, &camera.rotation());
        gl.uniform1f(u.has_map.as_ref(), if self.has_map { 1.0 } else { 0.0 });
        gl.uniform1f(u.grid_step.as_ref(), camera.grid_step_deg() as f32);
        gl.uniform1f(u.dpr.as_ref(), dpr as f32);
        gl.uniform1i(u.layer.as_ref(), self.layer.shader_index());
        gl.uniform1f(
            u.image_emissive.as_ref(),
            if self.layer.is_emissive() { 1.0 } else { 0.0 },
        );
        gl.uniform1f(
            u.has_imagery.as_ref(),
            if self.imagery_size.is_some() {
                1.0
            } else {
                0.0
            },
        );
        let sun = self.sun.unwrap_or([0.0, 0.0, 1.0]);
        gl.uniform3f(u.sun.as_ref(), sun[0], sun[1], sun[2]);
        gl.uniform1f(
            u.sun_on.as_ref(),
            if self.sun.is_some() { 1.0 } else { 0.0 },
        );
        gl.uniform1i(u.mode.as_ref(), mode);
        gl.uniform1i(u.proj.as_ref(), frame.proj_a);
        gl.uniform1f(u.flat_px.as_ref(), frame.flat_px);
        gl.uniform1f(u.cy.as_ref(), frame.cy[0]);
        gl.uniform1f(u.lon0.as_ref(), frame.lon0);
        gl.active_texture(GL::TEXTURE0);
        gl.bind_texture(GL::TEXTURE_2D, Some(&self.map));
        gl.uniform1i(u.map.as_ref(), 0);
        gl.active_texture(GL::TEXTURE1);
        gl.bind_texture(GL::TEXTURE_2D, Some(&self.ids));
        gl.uniform1i(u.ids.as_ref(), 1);
        // The line target; unbound (reads as zero) until lines are uploaded.
        gl.active_texture(GL::TEXTURE2);
        gl.bind_texture(GL::TEXTURE_2D, lines_tex);
        gl.uniform1i(u.lines.as_ref(), 2);
        gl.active_texture(GL::TEXTURE3);
        gl.bind_texture(GL::TEXTURE_2D, Some(&self.imagery));
        gl.uniform1i(u.imagery.as_ref(), 3);
        gl.active_texture(GL::TEXTURE4);
        gl.bind_texture(GL::TEXTURE_2D, Some(&self.ice));
        gl.uniform1i(u.ice.as_ref(), 4);
        // Always bound, so the sampler types never share a unit with another.
        gl.active_texture(GL::TEXTURE5);
        gl.bind_texture(GL::TEXTURE_2D_ARRAY, Some(&self.tiles));
        gl.uniform1i(u.tiles.as_ref(), 5);
        gl.active_texture(GL::TEXTURE6);
        gl.bind_texture(GL::TEXTURE_2D, Some(&self.pages));
        gl.uniform1i(u.pages.as_ref(), 6);
        // Detail IDs; the world raster stands in when there are none (the
        // shader then never reads it: u_idWin.w is 0).
        gl.active_texture(GL::TEXTURE8);
        match &self.id_detail {
            Some((t, w)) => {
                gl.bind_texture(GL::TEXTURE_2D, Some(t));
                gl.uniform4fv_with_f32_array(u.id_win.as_ref(), &w.uv());
            }
            None => {
                gl.bind_texture(GL::TEXTURE_2D, Some(&self.ids));
                gl.uniform4f(u.id_win.as_ref(), 0.0, 0.0, 0.0, 0.0);
            }
        }
        gl.uniform1i(u.ids_detail.as_ref(), 8);
        let tiles = self
            .tile_levels
            .filter(|_| self.layer.is_image() && self.imagery_size.is_some());
        gl.uniform1f(u.tiles_on.as_ref(), if tiles.is_some() { 1.0 } else { 0.0 });
        if let Some(l) = tiles {
            gl.uniform4f(
                u.tile_levels.as_ref(),
                l.base as f32,
                l.first as f32,
                l.max as f32,
                crate::tiles::LOD_BIAS as f32,
            );
        }
        gl.uniform1i(u.highlight.as_ref(), i32::from(self.highlight));
        let ramp: Vec<f32> = crate::view::DENSITY_RAMP
            .iter()
            .flatten()
            .map(|&c| f32::from(c) / 255.0)
            .collect();
        gl.uniform3fv_with_f32_array(u.density_ramp.as_ref(), &ramp);
        gl.uniform3fv_with_f32_array(u.line_colors.as_ref(), &self.line_class_colors());
        // The color table is 64 vec4s; `u_idColor[id / 4][id % 4]` is the color of id.
        // Fills fade out as the view zooms in (see `political_fill_amount`).
        let theme = self.layer.theme();
        let colors = if theme.is_some() {
            self.theme_classes.as_ref()
        } else {
            self.country_colors.as_ref()
        };
        // A thematic layer's classes, or a fill palette replacing the
        // political colors, both read `u_theme`.
        let palette: Option<Vec<[u8; 3]>> = match theme {
            Some(t) => Some(t.palette().to_vec()),
            None => self.fill_palette.clone(),
        };
        gl.uniform1i(
            u.fill_theme.as_ref(),
            i32::from(theme.is_none() && self.fill_palette.is_some()),
        );
        if let Some(p) = palette {
            let flat: Vec<f32> = p.iter().flatten().map(|&c| f32::from(c) / 255.0).collect();
            gl.uniform3fv_with_f32_array(u.theme.as_ref(), &flat);
        }
        // Where the detail window covers the view center, its texels set
        // how close the fills may go.
        let ids_width = match self.id_detail() {
            Some(w) => {
                let center = (camera.lat.to_degrees(), camera.lon.to_degrees());
                if w.contains(center.0, center.1, 2.0) {
                    w.equivalent_width().max(self.budget.ids_width)
                } else {
                    self.budget.ids_width
                }
            }
            None => self.budget.ids_width,
        };
        let fill = match colors {
            Some(_) if self.fills_always => 1.0,
            Some(_) => political_fill_amount(camera, ids_width),
            None => 0.0,
        };
        gl.uniform1f(u.political.as_ref(), fill as f32);
        if let Some(c) = colors {
            gl.uniform4fv_with_f32_array(u.id_color.as_ref(), c);
        }
        gl.active_texture(GL::TEXTURE0);
    }

    /// Fill the canvas with space and stars, unless the globe quad `bounds`
    /// already covers the whole screen.
    fn draw_space(&self, bounds: [f32; 4], dpr: f64) {
        if bounds == FULL_SCREEN {
            return;
        }
        let gl = &self.gl;
        let sp = &self.space;
        gl.use_program(Some(&sp.program));
        gl.uniform4f(sp.bounds.as_ref(), -1.0, -1.0, 1.0, 1.0);
        gl.uniform1f(sp.dpr.as_ref(), dpr as f32);
        gl.uniform1f(sp.scale.as_ref(), 1.0);
        gl.draw_arrays(GL::TRIANGLE_STRIP, 0, 4);
    }
}

/// Create or resize a line-pass target so it is exactly `w × h`.
fn ensure_line_target(
    gl: &GL,
    slot: &mut Option<LineTarget>,
    w: i32,
    h: i32,
) -> Result<(), JsValue> {
    if slot.as_ref().is_some_and(|t| t.w == w && t.h == h) {
        return Ok(());
    }
    if let Some(old) = slot.take() {
        gl.delete_framebuffer(Some(&old.fbo));
        gl.delete_texture(Some(&old.tex));
    }
    let tex = gl.create_texture().ok_or("failed to create texture")?;
    gl.bind_texture(GL::TEXTURE_2D, Some(&tex));
    gl.tex_storage_2d(GL::TEXTURE_2D, 1, GL::RGBA8, w, h);
    gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MIN_FILTER, GL::NEAREST as i32);
    gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MAG_FILTER, GL::NEAREST as i32);
    let fbo = gl
        .create_framebuffer()
        .ok_or("failed to create framebuffer")?;
    gl.bind_framebuffer(GL::FRAMEBUFFER, Some(&fbo));
    gl.framebuffer_texture_2d(
        GL::FRAMEBUFFER,
        GL::COLOR_ATTACHMENT0,
        GL::TEXTURE_2D,
        Some(&tex),
        0,
    );
    gl.bind_framebuffer(GL::FRAMEBUFFER, None);
    *slot = Some(LineTarget { fbo, tex, w, h });
    Ok(())
}

pub(crate) fn compile(gl: &GL, kind: u32, src: &str) -> Result<WebGlShader, JsValue> {
    let shader = gl.create_shader(kind).ok_or("failed to create shader")?;
    gl.shader_source(&shader, src);
    gl.compile_shader(&shader);
    if gl
        .get_shader_parameter(&shader, GL::COMPILE_STATUS)
        .as_bool()
        .unwrap_or(false)
    {
        Ok(shader)
    } else {
        Err(gl.get_shader_info_log(&shader).unwrap_or_default().into())
    }
}

pub(crate) fn link(gl: &GL, vs: &WebGlShader, fs: &WebGlShader) -> Result<WebGlProgram, JsValue> {
    let program = gl.create_program().ok_or("failed to create program")?;
    gl.attach_shader(&program, vs);
    gl.attach_shader(&program, fs);
    gl.link_program(&program);
    if gl
        .get_program_parameter(&program, GL::LINK_STATUS)
        .as_bool()
        .unwrap_or(false)
    {
        Ok(program)
    } else {
        Err(gl.get_program_info_log(&program).unwrap_or_default().into())
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn theme_slots_match_the_shader() {
        assert!(FRAG_SRC.contains(&format!("u_theme[{THEME_SLOTS}]")));
        assert!((crate::thematic::NO_DATA as usize) < THEME_SLOTS);
        assert_eq!(crate::history_lang::SLOTS, THEME_SLOTS);
    }

    #[test]
    fn line_classes_match_the_shader() {
        assert!(FRAG_SRC.contains(&format!("u_lineColors[{MAX_LINE_CLASSES}]")));
        assert!(FRAG_SRC.contains(&format!("min(lineClass, {MAX_LINE_CLASSES})")));
    }

    fn fill_cam(proj: Projection, lat: f64, lon: f64, km: f64, w: f64, h: f64) -> Camera {
        let mut c = Camera::new(lat, lon, km / crate::camera::EARTH_RADIUS_KM);
        c.width = w;
        c.height = h;
        c.set_projection(proj);
        c
    }

    #[test]
    fn political_fills_fade_out_at_close_zoom() {
        // The visual-test views: whole globe and mid zoom keep full fills,
        // the closest zoom (400 km) has none, on the high-tier raster.
        let at = |km, w, h, ids| {
            political_fill_amount(&fill_cam(Projection::Globe, 47.0, 8.5, km, w, h), ids)
        };
        assert_eq!(at(15_000.0, 800.0, 600.0, 4096), 1.0);
        assert_eq!(at(1_500.0, 800.0, 600.0, 4096), 1.0);
        assert_eq!(at(400.0, 800.0, 600.0, 4096), 0.0);
        // Monotonic: never stronger when closer.
        let mut prev = 1.0;
        for km in (400..=3000).rev().step_by(50) {
            let a = at(km as f64, 800.0, 600.0, 4096);
            assert!(
                (0.0..=1.0).contains(&a) && a <= prev + 1e-12,
                "{km} km: {a}"
            );
            prev = a;
        }
        // The coarser low-tier raster fades out at a higher altitude.
        assert!(at(900.0, 800.0, 600.0, 2048) < at(900.0, 800.0, 600.0, 4096));
    }

    #[test]
    fn fill_fade_tracks_texel_size_on_screen() {
        // Below the start threshold the fills are full, past the end they are
        // gone, in between they are partial.
        let texel_km = 2.0 * std::f64::consts::PI * crate::camera::EARTH_RADIUS_KM / 4096.0;
        for km in [3000.0, 2000.0, 1000.0, 800.0, 600.0, 500.0] {
            let c = fill_cam(Projection::Globe, 0.0, 0.0, km, 800.0, 600.0);
            let px = texel_km / c.km_per_pixel();
            let a = political_fill_amount(&c, 4096);
            if px < FILL_FADE_START_PX - 0.01 {
                assert!((a - 1.0).abs() < 1e-9, "{km} km: {px} px/texel gives {a}");
            } else if px > FILL_FADE_END_PX + 0.01 {
                assert!(a.abs() < 1e-9, "{km} km: {px} px/texel gives {a}");
            } else if px > FILL_FADE_START_PX + 0.01 && px < FILL_FADE_END_PX - 0.01 {
                assert!(a > 0.0 && a < 1.0, "{km} km: {px} px/texel gives {a}");
            }
        }
    }

    #[test]
    fn fill_fade_works_in_every_projection_pole_seam_and_bearing() {
        for proj in [
            Projection::Globe,
            Projection::Equirectangular,
            Projection::Mercator,
            Projection::Robinson,
            Projection::Mollweide,
        ] {
            for (lat, lon) in [
                (0.0, 0.0),
                (0.0, 180.0),
                (0.0, -180.0),
                (80.0, 179.9),
                (-60.0, -179.9),
            ] {
                let far = fill_cam(proj, lat, lon, 15_000.0, 800.0, 600.0);
                assert_eq!(
                    political_fill_amount(&far, 4096),
                    1.0,
                    "{proj:?} {lat},{lon}"
                );
                let near = fill_cam(proj, lat, lon, 100.0, 800.0, 600.0);
                assert_eq!(
                    political_fill_amount(&near, 4096),
                    0.0,
                    "{proj:?} {lat},{lon}"
                );
            }
        }
        // Poles centered on the globe, and a rotated view.
        for lat in [90.0, -90.0] {
            let c = fill_cam(Projection::Globe, lat, 0.0, 400.0, 800.0, 600.0);
            assert_eq!(political_fill_amount(&c, 4096), 0.0, "{lat}");
        }
        let mut c = fill_cam(Projection::Globe, 47.0, 8.5, 400.0, 800.0, 600.0);
        c.bearing = 2.3;
        assert_eq!(political_fill_amount(&c, 4096), 0.0);
    }

    #[test]
    fn fill_fade_is_safe_on_bad_input() {
        let mut c = fill_cam(Projection::Globe, 0.0, 0.0, 400.0, 800.0, 600.0);
        assert_eq!(political_fill_amount(&c, 0), 0.0, "zero-width raster");
        c.lat = f64::NAN;
        let a = political_fill_amount(&c, 4096);
        assert!((0.0..=1.0).contains(&a));
        let mut c = fill_cam(Projection::Globe, 0.0, 0.0, 400.0, 800.0, 600.0);
        c.width = f64::INFINITY;
        let a = political_fill_amount(&c, 4096);
        assert!((0.0..=1.0).contains(&a));
        // A flat map whose center row is off the map (beyond Mercator's limit).
        let c = fill_cam(Projection::Mercator, 89.9, 0.0, 400.0, 800.0, 600.0);
        let a = political_fill_amount(&c, 4096);
        assert!((0.0..=1.0).contains(&a));
    }

    use super::*;

    // The tests below read the shader sources as written (with comments), so
    // they shadow the minified build-time constants imported above.
    const VERT_SRC: &str = include_str!("shaders/globe.vert");
    const FRAG_SRC: &str = include_str!("shaders/globe.frag");
    const SPACE_FRAG_SRC: &str = include_str!("shaders/space.frag");
    const BLIT_FRAG_SRC: &str = include_str!("shaders/blit.frag");
    const LINE_VERT_SRC: &str = include_str!("shaders/line.vert");
    const LINE_FRAG_SRC: &str = include_str!("shaders/line.frag");

    include!("../shader_minify.rs");

    /// The minified shaders that are embedded in the wasm.
    const MINIFIED: [(&str, &str); 6] = [
        ("globe.vert", super::VERT_SRC),
        ("globe.frag", super::FRAG_SRC),
        ("space.frag", super::SPACE_FRAG_SRC),
        ("blit.frag", super::BLIT_FRAG_SRC),
        ("line.vert", super::LINE_VERT_SRC),
        ("line.frag", super::LINE_FRAG_SRC),
    ];
    const SOURCES: [&str; 6] = [
        VERT_SRC,
        FRAG_SRC,
        SPACE_FRAG_SRC,
        BLIT_FRAG_SRC,
        LINE_VERT_SRC,
        LINE_FRAG_SRC,
    ];

    #[test]
    fn minified_shaders_keep_structure_and_line_numbers() {
        for ((name, built), src) in MINIFIED.iter().zip(SOURCES) {
            // What is embedded is what minify() produces from the source.
            assert_eq!(*built, minify(src), "{name}: stale build output");
            assert!(
                built.starts_with("#version 300 es\n"),
                "{name}: #version not first"
            );
            assert_eq!(built.lines().count(), src.lines().count(), "{name}");
            assert!(!built.contains("//"), "{name}: comment left");
            for (n, (m, s)) in built.lines().zip(src.lines()).enumerate() {
                let code = s.split("//").next().unwrap().trim();
                assert_eq!(m, code, "{name}:{}", n + 1);
                // Preprocessor lines stay directives.
                if s.trim_start().starts_with('#') {
                    assert!(m.starts_with('#'), "{name}:{} lost directive", n + 1);
                }
            }
            // Dropping comments and indentation must not change the tokens.
            let toks = |t: &str| -> Vec<String> {
                t.lines()
                    .map(|l| {
                        let code = l.split("//").next().unwrap();
                        code.split_whitespace().collect::<Vec<_>>().join(" ")
                    })
                    .collect()
            };
            assert_eq!(toks(built), toks(src), "{name}: tokens changed");
        }
    }

    #[test]
    fn shader_sources_have_no_string_literals_or_block_comments() {
        // minify() splits on "//" and so assumes these never appear.
        for src in SOURCES {
            for line in src.lines() {
                let code = line.split("//").next().unwrap();
                assert!(!code.contains('"'), "string literal in shader");
                assert!(!line.contains("/*"), "block comment in shader");
            }
        }
    }

    fn dev(max: u32, mem: Option<f64>, coarse: bool) -> DeviceInfo {
        DeviceInfo {
            max_texture_size: max,
            device_memory_gb: mem,
            coarse_pointer: coarse,
        }
    }

    const MB: f64 = 1024.0 * 1024.0;

    #[test]
    fn desktop_keeps_full_resolution() {
        let b = choose_budget(&dev(16384, Some(8.0), false), None);
        assert_eq!((b.map_width, b.ids_width), (8192, 4096));
        // No deviceMemory (Safari, Firefox) on a fine pointer is a desktop.
        let b = choose_budget(&dev(8192, None, false), None);
        assert_eq!(b.map_width, 8192);
    }

    #[test]
    fn mobile_and_low_memory_get_the_small_tier() {
        for d in [
            dev(16384, None, true),
            dev(16384, Some(8.0), true),
            dev(16384, Some(4.0), false),
            dev(16384, Some(0.5), false),
            dev(4096, None, false),
            dev(4096, Some(8.0), false),
        ] {
            let b = choose_budget(&d, None);
            assert_eq!((b.map_width, b.ids_width), (4096, 2048), "{d:?}");
            let (map, ids) = budget_bytes(&b);
            assert_eq!(b.ice_width, 2048, "{d:?}");
            assert!((map + ids + ice_bytes(&b)) as f64 / MB < 25.0, "{d:?}");
        }
    }

    #[test]
    fn budget_bytes_matches_the_documented_figures() {
        let (map, ids) = budget_bytes(&TextureBudget {
            map_width: 8192,
            ids_width: 4096,
            ice_width: 4096,
            imagery_width: 4096,
            tile_slots: 96,
        });
        assert!((map as f64 / MB - 42.7).abs() < 0.1);
        assert_eq!(ids as f64 / MB, 8.0);
        let (map, ids) = budget_bytes(&TextureBudget {
            map_width: 4096,
            ids_width: 2048,
            ice_width: 2048,
            imagery_width: 2048,
            tile_slots: 32,
        });
        assert!((map as f64 / MB - 10.7).abs() < 0.1);
        assert_eq!(ids as f64 / MB, 2.0);
    }

    #[test]
    fn ice_budget_is_half_the_map_width() {
        let high = choose_budget(&dev(16384, Some(8.0), false), None);
        assert_eq!(high.ice_width, 4096);
        assert!((ice_bytes(&high) as f64 / MB - 10.7).abs() < 0.1);
        let low = choose_budget(&dev(16384, None, true), None);
        assert_eq!(low.ice_width, 2048);
        assert!((ice_bytes(&low) as f64 / MB - 2.7).abs() < 0.1);
        // Clamped with the map to a small GPU limit.
        let tiny = choose_budget(&dev(1024, None, false), Some(TierOverride::High));
        assert_eq!(tiny.ice_width, tiny.map_width / 2);
    }

    #[test]
    fn imagery_budget_per_tier() {
        let high = choose_budget(&dev(16384, Some(8.0), false), None);
        assert_eq!(high.imagery_width, 4096);
        assert!((imagery_bytes(&high) as f64 / MB - 42.7).abs() < 0.1);
        for d in [
            dev(16384, Some(2.0), true),
            dev(16384, Some(0.5), false),
            dev(4096, None, false),
        ] {
            let low = choose_budget(&d, None);
            assert_eq!(low.imagery_width, 2048, "{d:?}");
            assert!((imagery_bytes(&low) as f64 / MB - 10.7).abs() < 0.1);
        }
        // The forced tiers and the GPU limit apply to the imagery too.
        let forced = choose_budget(&dev(16384, Some(8.0), false), Some(TierOverride::Low));
        assert_eq!(forced.imagery_width, 2048);
        let small = choose_budget(&dev(1024, None, false), Some(TierOverride::High));
        assert_eq!(small.imagery_width, 1024);
    }

    #[test]
    fn tile_budget_per_tier() {
        let high = choose_budget(&dev(16384, Some(8.0), false), None);
        assert_eq!(high.tile_slots, 96);
        assert!((tile_bytes(&high) as f64 / MB - 24.37).abs() < 0.01);
        let low = choose_budget(&dev(16384, Some(2.0), true), None);
        assert_eq!(low.tile_slots, 32);
        assert!((tile_bytes(&low) as f64 / MB - 8.12).abs() < 0.01);
        // WebGL2 guarantees 256 array layers, and slots fit the page table's 16 bits.
        assert!(high.tile_slots <= 256);
    }

    #[test]
    fn sizes_never_exceed_the_gpu_limit() {
        let b = choose_budget(&dev(2048, None, false), None);
        assert_eq!((b.map_width, b.ids_width), (2048, 2048));
        let b = choose_budget(&dev(3000, None, false), Some(TierOverride::High));
        assert_eq!((b.map_width, b.ids_width), (2048, 2048));
        // Nonsense limits still give a usable size.
        let b = choose_budget(&dev(0, None, false), None);
        assert_eq!(b.map_width, 1024);
    }

    #[test]
    fn override_wins() {
        let phone = dev(16384, Some(2.0), true);
        assert_eq!(
            choose_budget(&phone, Some(TierOverride::High)).map_width,
            8192
        );
        let desktop = dev(16384, Some(8.0), false);
        assert_eq!(
            choose_budget(&desktop, Some(TierOverride::Low)).map_width,
            4096
        );
    }

    #[test]
    fn debug_ctxloss_query_parsing() {
        assert!(!parse_debug_ctxloss(""));
        assert!(parse_debug_ctxloss("?debug=ctxloss"));
        assert!(parse_debug_ctxloss("?tex=low&debug=ctxloss"));
        assert!(!parse_debug_ctxloss("?debug=ctxlossy"));
        assert!(!parse_debug_ctxloss("?debug=other"));
    }

    #[test]
    fn tier_query_parsing() {
        assert_eq!(parse_tier(""), None);
        assert_eq!(parse_tier("?tex=low"), Some(TierOverride::Low));
        assert_eq!(parse_tier("?a=1&tex=high"), Some(TierOverride::High));
        assert_eq!(parse_tier("?tex=huge"), None);
    }

    /// Every uniform the renderer looks up must be declared in the shader,
    /// or WebGL silently returns no location and the value is dropped.
    #[test]
    fn uniforms_are_declared_in_shader() {
        let declared: Vec<&str> = FRAG_SRC
            .lines()
            .chain(VERT_SRC.lines())
            .chain(MORPH_VERT_SRC.lines())
            .filter_map(|l| l.trim().strip_prefix("uniform "))
            .filter_map(|l| l.split(';').next()?.split_whitespace().last())
            .map(|n| n.split('[').next().unwrap_or(n))
            .collect();
        for name in [
            "u_res",
            "u_dist",
            "u_tanHalfFov",
            "u_rot",
            "u_map",
            "u_lines",
            "u_hasMap",
            "u_gridStep",
            "u_dpr",
            "u_layer",
            "u_imagery",
            "u_tiles",
            "u_pages",
            "u_tilesOn",
            "u_tileLevels",
            "u_hasImagery",
            "u_imageEmissive",
            "u_ids",
            "u_idsDetail",
            "u_idWin",
            "u_ice",
            "u_highlight",
            "u_idColor",
            "u_theme",
            "u_fillTheme",
            "u_densityRamp",
            "u_lineColors",
            "u_political",
            "u_sun",
            "u_sunOn",
            "u_bounds",
            "u_scale",
            "u_mode",
            "u_proj",
            "u_flatPx",
            "u_cy",
            "u_lon0",
            "u_globe",
            "u_projA",
            "u_projB",
            "u_mix",
            "u_cyAB",
        ] {
            assert!(declared.contains(&name), "{name} missing from globe.frag");
            let lookup = format!("u(\"{name}\")");
            assert!(
                include_str!("render.rs").contains(&lookup),
                "{name} not looked up"
            );
        }
    }

    /// The space and blit programs share the vertex shader with the globe.
    #[test]
    fn space_and_blit_uniforms_are_declared() {
        let render_src = include_str!("render.rs");
        for (src, names, prefix) in [
            (SPACE_FRAG_SRC, ["u_dpr", "u_scale"], "su"),
            (BLIT_FRAG_SRC, ["u_src", "u_res"], "bu"),
        ] {
            for name in names {
                let decl = format!(" {name};");
                assert!(src.contains(&decl), "{name} undeclared");
                let lookup = format!("{prefix}(\"{name}\")");
                assert!(render_src.contains(&lookup), "{name} not looked up");
            }
            assert!(render_src.contains(&format!("{prefix}(\"u_bounds\")")));
        }
        assert!(VERT_SRC.contains(" u_bounds;"));
    }

    /// Text of a top-level GLSL function, from its signature to the closing
    /// brace at column 0.
    fn glsl_fn<'a>(src: &'a str, signature: &str) -> &'a str {
        let start = src.find(signature).expect("function present");
        let end = start + src[start..].find("\n}").expect("function end") + 2;
        &src[start..end]
    }

    /// Stars are drawn by two shaders (under the globe quad and outside it).
    /// They must agree exactly, or the quad edge would show.
    #[test]
    fn star_code_matches_between_globe_and_space_shaders() {
        for sig in ["float hash(vec2 p)", "vec3 space(vec2 frag)"] {
            assert_eq!(
                glsl_fn(FRAG_SRC, sig),
                glsl_fn(SPACE_FRAG_SRC, sig),
                "{sig}"
            );
        }
    }

    /// Same check for the line program, whose lookups use `lu(...)`.
    #[test]
    fn line_uniforms_are_declared_in_shaders() {
        let declared: Vec<&str> = LINE_VERT_SRC
            .lines()
            .chain(LINE_FRAG_SRC.lines())
            .filter_map(|l| l.trim().strip_prefix("uniform "))
            .filter_map(|l| l.split(';').next()?.split_whitespace().last())
            .map(|n| n.split('[').next().unwrap_or(n))
            .collect();
        for name in [
            "u_res",
            "u_dist",
            "u_tanHalfFov",
            "u_rot",
            "u_width",
            "u_strength",
            "u_lon0",
            "u_projA",
            "u_projB",
            "u_mix",
            "u_cyAB",
            "u_flatPx",
            "u_shift",
            "u_clip",
            "u_class",
        ] {
            assert!(declared.contains(&name), "{name} missing from line shaders");
            let lookup = format!("lu(\"{name}\")");
            assert!(
                include_str!("render.rs").contains(&lookup),
                "{name} not looked up"
            );
        }
    }

    #[test]
    fn morph_grid_covers_the_sphere_and_fits_16_bit_indices() {
        let (verts, indices) = morph_grid();
        assert_eq!(verts.len() / 2, 361 * 181);
        assert!(verts.len() / 2 <= u16::MAX as usize + 1);
        assert_eq!(indices.len(), 360 * 180 * 6);
        assert!(indices.iter().all(|&i| (i as usize) < verts.len() / 2));
        let lats: Vec<f32> = verts.chunks(2).map(|v| v[0]).collect();
        let lons: Vec<f32> = verts.chunks(2).map(|v| v[1]).collect();
        let max = |v: &[f32]| v.iter().cloned().fold(f32::MIN, f32::max);
        let min = |v: &[f32]| v.iter().cloned().fold(f32::MAX, f32::min);
        assert!((max(&lats) - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert!((min(&lats) + std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert!((max(&lons) - std::f32::consts::PI).abs() < 1e-6);
        assert!((min(&lons) + std::f32::consts::PI).abs() < 1e-6);
    }

    #[test]
    fn blend_picks_the_shader_path() {
        assert_eq!(blend_mode(&Blend::settled(Projection::Globe)), MODE_GLOBE);
        assert_eq!(blend_mode(&Blend::settled(Projection::Robinson)), MODE_FLAT);
        let mid = Blend {
            a: Projection::Globe,
            b: Projection::Mercator,
            t: 0.4,
        };
        assert_eq!(blend_mode(&mid), MODE_MORPH);
        // The ends of a morph are the exact paths.
        assert_eq!(blend_mode(&Blend { t: 0.0, ..mid }), MODE_GLOBE);
        assert_eq!(blend_mode(&Blend { t: 1.0, ..mid }), MODE_FLAT);
        // The mode numbers are the ones globe.frag branches on.
        for (name, v) in [
            ("0", MODE_GLOBE),
            ("1", MODE_FLAT),
            ("2", MODE_MORPH),
            ("3", MODE_SPACE),
        ] {
            assert!(
                FRAG_SRC.contains(&format!("u_mode == {name}")) || name == "2",
                "{name}"
            );
            assert_eq!(v.to_string(), name);
        }
    }

    #[test]
    fn draws_are_blocked_only_while_lost() {
        let mut c = ContextState::default();
        assert!(!c.is_lost());
        c.on_lost();
        assert!(c.is_lost());
        assert!(!c.on_restored());
        assert!(!c.is_lost());
    }

    #[test]
    fn restore_reuploads_a_loaded_map() {
        let mut c = ContextState::default();
        assert!(c.on_map_loaded());
        c.on_lost();
        assert!(c.on_restored(), "loaded map must be uploaded again");
    }

    #[test]
    fn restore_before_map_loaded_uploads_nothing() {
        let mut c = ContextState::default();
        c.on_lost();
        assert!(!c.on_restored());
        // Data arriving later uploads immediately.
        assert!(c.on_map_loaded());
    }

    #[test]
    fn map_loaded_while_lost_is_deferred_until_restore() {
        let mut c = ContextState::default();
        c.on_lost();
        assert!(!c.on_map_loaded(), "no GL calls while lost");
        assert!(c.on_restored(), "deferred map uploads on restore");
    }

    #[test]
    fn repeated_loss_and_restore_cycles() {
        let mut c = ContextState::default();
        c.on_map_loaded();
        for _ in 0..3 {
            c.on_lost();
            c.on_lost(); // duplicate events are harmless
            assert!(c.on_restored());
            assert!(!c.is_lost());
        }
    }

    #[test]
    fn ids_loaded_while_lost_are_deferred_until_restore() {
        let mut c = ContextState::default();
        c.on_lost();
        assert!(!c.on_ids_loaded(), "no GL calls while lost");
        c.on_restored();
        assert!(c.ids_need_upload(), "deferred raster uploads on restore");
    }

    #[test]
    fn loaded_ids_are_reuploaded_on_each_restore() {
        let mut c = ContextState::default();
        assert!(!c.ids_need_upload());
        assert!(c.on_ids_loaded());
        for _ in 0..2 {
            c.on_lost();
            c.on_restored();
            assert!(c.ids_need_upload());
        }
    }

    #[test]
    fn shaders_target_glsl_es_300() {
        assert!(VERT_SRC.starts_with("#version 300 es"));
        assert!(FRAG_SRC.starts_with("#version 300 es"));
        assert!(MORPH_VERT_SRC.starts_with("#version 300 es"));
        assert!(LINE_VERT_SRC.starts_with("#version 300 es"));
        assert!(LINE_FRAG_SRC.starts_with("#version 300 es"));
    }
}
