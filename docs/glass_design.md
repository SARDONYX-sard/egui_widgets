# egui Glassmorphism — Design and Implementation Spec

## 1. Overview

Achieve a glassmorphism effect in Rust / egui close to Windows 11 Acrylic or the macOS Glass Material.

Rather than a plain translucent background, the glass look is built from these elements combined:

- Background blur
- Translucent tint
- Transparency
- Thin border
- Corner radius
- Subtle shadow
- Material changes on hover and press
- Natural color blending with the background

Drawing is gathered into egui_glass as far as possible and kept separate from application-specific UI logic.

## 2. Constraints in egui

egui is an immediate mode GUI. Its ordinary Painter and Frame have no background blur equivalent to CSS `backdrop-filter`.

For example, the following only draws a translucent background; nothing behind it gets blurred.

```rust
ui.painter().rect_filled(
    rect,
    corner_radius,
    Color32::from_rgba_unmultiplied(30, 30, 30, 180),
);
```

Real glassmorphism needs the background image or the already-rendered framebuffer, blurred, and the blurred result drawn into the glass area.

## 3. Ways to Blur the Background

### 3.1 Wallpaper Sampling

Blur the background image ahead of time, and sample the region matching each UI element's position.

Suits applications that draw a wallpaper across the whole window, such as Moon VFS.

Flow:

```text
Wallpaper Image
    |
    +-- Original Texture
    |
    +-- Blurred Texture (Panel)
    |
    +-- Blurred Texture (Window)
    |
    +-- Blurred Texture (Menu)
```

Each UI element computes UV coordinates on the wallpaper from its own screen coordinates, and draws the matching blurred texture.

Pros:

- Works with egui's standard texture drawing.
- Needs nothing specific to wgpu or OpenGL.
- The blur can be produced on the CPU.
- Textures can be shared between UI elements.
- No blurring every frame.
- Relatively cheap to implement.

Cons:

- UI elements behind the glass, other than the wallpaper, are not blurred.
- Text and icons behind a window do not show through.
- It is not a real framebuffer backdrop blur.

This is the default for ordinary panels, windows, menus and tooltips.

### 3.2 Framebuffer Backdrop Blur

Copy the already-rendered background into a GPU texture, blur it, and draw it into the glass area.

```text
Background Rendering
    |
    v
Offscreen Texture
    |
    v
Downsample
    |
    v
Horizontal Blur
    |
    v
Vertical Blur
    |
    v
Glass Material Composite
    |
    v
Foreground UI Rendering
```

Pros:

- Blurs the UI elements behind, not just the wallpaper.
- A real backdrop blur.
- Overlapping windows are shown accurately.

Cons:

- Strongly tied to the rendering backend.
- Needs an offscreen texture and an extra render pass.
- Cannot be done with egui's standard Painter alone.
- Draw order and GPU resource management get complicated.
- More GPU load and memory use.

Treat this as a future extension, clearly separate from Wallpaper Sampling.

## 4. Glass Material

The parameters that make up the glass look are shared.

The struct below is a design example, not the definition of an existing API.

```rust
pub struct GlassMaterial {
    pub blur_radius: f32,
    pub opacity: f32,
    pub tint: Color32,
    pub corner_radius: f32,
    pub border_color: Color32,
    pub border_width: f32,
    pub shadow: Shadow,
}
```

UI elements do not each implement their own background color or blur; they use the shared drawing through GlassMaterial.

### 4.1 Kinds of Material

```rust
pub enum GlassKind {
    Panel,
    Window,
    Menu,
    Tooltip,
}
```

Each kind of material gets its own blur strength, transparency, corner radius and border.

## 5. Glass Material Draw Order

A glass area is drawn in this order:

```text
Foreground Content
-------------------------
Border / Highlight
-------------------------
Tint Layer
-------------------------
Blurred Background
-------------------------
Original Background
```

The actual draw order is bottom to top:

1. Draw the wallpaper or background.
2. Draw the glass area's shadow, if needed.
3. Draw the blurred background.
4. Composite the translucent tint.
5. Draw the border and highlights.
6. Draw text, icons and widgets.

The foreground content is never blurred.

Keeping text and icons sharp matters.

## 6. Wallpaper Sampling

### 6.1 Coordinate System

Use screen coordinates so the glass area lines up with the wallpaper.

Never just shrink the whole wallpaper into the glass area.

The following UV calculation is an example for a wallpaper stretched over the whole `background_rect`.

```rust
fn wallpaper_uv(
    rect: Rect,
    background_rect: Rect,
) -> Rect {
    let size = background_rect.size();

    Rect::from_min_max(
        pos2(
            (rect.min.x - background_rect.min.x) / size.x,
            (rect.min.y - background_rect.min.y) / size.y,
        ),
        pos2(
            (rect.max.x - background_rect.min.x) / size.x,
            (rect.max.y - background_rect.min.y) / size.y,
        ),
    )
}
```

An implementation also has to account for:

- The wallpaper's Cover / Contain / Stretch setting
- The wallpaper's aspect ratio
- Cropping and placement
- Window size
- DPI scaling
- `pixels_per_point`
- The viewport's origin
- Drawing outside the background area

The original wallpaper drawing and the Glass Material use the same coordinate transform.

Skip the UV calculation when the background area has zero size.

### 6.2 Drawing the Texture

```rust
painter.image(
    texture_id,
    rect,
    uv,
    Color32::WHITE,
);
```

A rectangle drawn with `Painter::image` is not clipped to rounded corners; where rounded corners are needed, use a dedicated mesh or a suitable mask.

The Painter's `clip_rect` is a rectangular clip and does not substitute for rounded-corner clipping.

## 7. Blurring

### 7.1 Gaussian Blur

Apply a Gaussian blur to the wallpaper.

Instead of computing a 2D Gaussian blur directly, split it into horizontal and vertical passes.

```text
Original Image
    |
    v
Horizontal Gaussian Blur
    |
    v
Vertical Gaussian Blur
    |
    v
Blurred Image
```

A separable Gaussian blur cuts the amount of computation.

If an existing image-processing library is available, its Gaussian blur may be reused.

### 7.2 Downsampling

When a strong blur is needed, shrink the wallpaper before blurring it.

```text
Original Wallpaper
    |
    v
Downsample (1/2 or 1/4)
    |
    v
Gaussian Blur
    |
    v
Blurred Texture
```

Pros:

- Less CPU time
- Less GPU memory
- Less texture upload
- Strong blurs become efficient

Correct the blur radius for the downsample factor.

### 7.3 Blur Radius

Define clearly whether the blur radius means logical pixels, image pixels or the Gaussian sigma.

The visible blur strength should not change much across image resolutions and DPI settings.

A blur radius of 0 uses the original background texture.

## 8. Blur Cache

Never blur every frame.

Cache the blurred textures and share them between UI elements.

### 8.1 Cache Structure

```text
GlassBackgroundCache
    |
    +-- Original Wallpaper
    |
    +-- Panel Blur Texture
    |
    +-- Window Blur Texture
    |
    +-- Menu Blur Texture
```

Materials that use the same wallpaper and blur radius can share a texture.

### 8.2 Cache Key

The cache key includes, as needed:

- The wallpaper's identifier
- The wallpaper's update generation
- Blur radius
- Downsample scale
- The size of the image being generated
- The scaling factor, if the result depends on DPI

Values that can change at composite time, such as tint, opacity and border color, are not part of the blur cache key.

### 8.3 Cache Invalidation

Regenerate only the textures needed, when:

- The wallpaper changes
- The wallpaper's contents are updated
- The blur radius changes
- The downsample scale changes
- The resolution the texture is generated at changes

Moving or resizing a window alone must not needlessly regenerate the blur cache built from the source image.

### 8.4 TextureHandle

Hold an `egui::TextureHandle` to manage the texture's lifetime.

```rust
pub struct GlassBackgroundCache {
    original: Option<TextureHandle>,
    blurred: HashMap<BlurCacheKey, TextureHandle>,
}
```

Do not call `Context::load_texture` every frame.

Free textures no longer needed so the cache does not grow without bound.

## 9. Panel Material

For wide, always-visible areas such as the mod list or the information panel on the right.

Characteristics:

- Weak background blur
- Low tint opacity
- Keeps the wallpaper's colors and patterns
- Keeps content readable
- A material that does not feel heavy over long use

Recommended defaults:

```text
panel_blur    = 3.0
panel_opacity = 0.20
```

The mod list and the right panel are drawn as separate glass areas.

They may share the same blur texture, but each has its own draw rect.

## 10. Window Material

For standalone windows such as GlassWindow or the Instance Manager.

Characteristics:

- Stronger background blur than a panel
- Looks separated from the background
- Moderate transparency
- Understated border
- Shadow where needed

Recommended default:

```text
window_blur = 12.0
```

Non-overlay windows get a thin border so their edge against the background stays clear.

If GlassWindow's look is already established, do not change its material needlessly.

## 11. Menu Material

The same Glass Material applies to all of these:

- Context menus
- Dropdown menus
- Popup menus
- Submenus
- ComboBox popups

Recommended defaults:

```text
menu_blur    = 18.0
menu_opacity = 0.72
menu_radius  = 10.0
```

A menu is a transient control surface, so it is more opaque than a panel.

Text and icons behind it should not show through too much.

### 11.1 Shared Drawing

Do not implement a separate Glass Material per menu.

Provide shared drawing inside egui_glass.

API sketch:

```rust
egui_glass::frost::menu_contents(...)
```

These are shared:

- Background blur
- Tint
- Corner radius
- Border
- Shadow
- Inner margin
- Material settings

Submenus use the same material settings as their parent menu.

### 11.2 Avoiding Double Backgrounds

egui's standard popup frame and the custom Glass Material must not both be drawn.

The standard frame's opaque fill must not cover the Glass Material.

Existing popup positioning, input handling, closing and layer management are kept, however.

## 12. Tooltip Material

Tooltips also use a Glass Material consistent with menus.

API sketch:

```rust
egui_glass::frost::tooltip_contents(...)
```

Characteristics:

- Clearly separated from the background.
- Short text is easy to read.
- Uses the same material as menus.
- Avoids heavy shadows and decoration.
- Showing a tooltip does not change the existing layout.

Tooltips with keyboard shortcuts use the same material.

Example:

```text
Rename (F2)
Open folder (Ctrl+Enter)
```

## 13. Tint and Opacity

The tint is a translucent color layer composited over the blurred background.

Conceptual blend:

```text
result = blurred_background * (1 - opacity)
       + tint_color * opacity
```

Do not confuse this opacity with the transparency of the whole material.

Recommended definition:

- 0.0: no tint
- 1.0: fully covered by the tint color

The dark theme uses a dark tint.

The light theme uses a light tint.

Colors come from the existing theme settings, not fixed values.

Mind the alpha representation `Color32` uses, and avoid premultiplying twice when blending colors by hand.

## 14. Corner Radius

The background, tint and border of a glass area share the same rounded corners.

```text
+--------------------------+
| Blurred Background       |
| Tint                     |
| Foreground Content       |
+--------------------------+
```

The blurred background must not spill outside the rounded area.

### 14.1 Mesh Approach

Generate the vertices and UV coordinates of a rounded rectangle and draw it as a textured mesh.

```rust
let mesh = Mesh::with_texture(texture_id);

// Generate rounded rectangle vertices.
// Assign wallpaper UV coordinates.
// Generate triangle indices.

painter.add(Shape::mesh(mesh));
```

Vertex UVs are computed from the transform that maps the whole wallpaper.

Use a subdivision count suited to the corner size.

Anti-alias the edges where needed.

## 15. Border and Shadow

### 15.1 Border

The Glass Material's edge uses a thin stroke.

- Dark theme: a light border with low alpha.
- Light theme: a dark border with low alpha.
- Avoid harsh bright white lines.
- Matches the material's corner radius.
- Adjustable per theme.

The border expresses the glass's outline; it is not a loud decoration.

### 15.2 Shadow

For elements floating above the background: windows, menus, tooltips.

Panels as a rule get no strong shadow.

The shadow separates an element from the background, but avoid heavy black shadows.

## 16. Widget Glass Interaction

Controls such as Button, SelectableLabel and icon buttons are drawn on top of the Glass Material.

Widgets do not get their own background blur.

### 16.1 States

| State    | Look                                        |
| -------- | ------------------------------------------- |
| Normal   | Transparent or low opacity                  |
| Hovered  | Stronger tint                               |
| Active   | Stronger tint than hovered                  |
| Selected | Uses the theme's accent color               |
| Disabled | Foreground and tint are toned down          |

In the dark theme, hovered and active states are darker or more opaque than normal so the target is clear.

### 16.2 Animation

Use egui's existing animation support to smooth state changes.

```rust
let hover = ui.ctx().animate_bool(
    response.id,
    response.hovered(),
);
```

Do not regenerate the blur texture on hover.

Animate by interpolating tint and opacity.

### 16.3 Icons

Existing colored toolbar icons are kept.

Places such as the context menu's quick actions use monochrome icons that follow the theme.

Dangerous actions use a suitable warning color.

## 17. Custom Theme Settings

Glass Material settings can be changed from the custom theme.

Example settings struct:

```rust
pub struct GlassTheme {
    pub panel_blur: f32,
    pub panel_opacity: f32,

    pub window_blur: f32,
    pub window_opacity: f32,

    pub menu_blur: f32,
    pub menu_opacity: f32,
    pub menu_radius: f32,
}
```

Recommended defaults:

| Setting       | Value |
| ------------- | ----: |
| panel_blur    |   3.0 |
| panel_opacity |  0.20 |
| window_blur   |  12.0 |
| menu_blur     |  18.0 |
| menu_opacity  |  0.72 |
| menu_radius   |  10.0 |

Settings whose look is already established, such as window opacity, keep their existing values.

### 17.1 When Settings Change

Blur radius changes:

- Update the matching blur cache.

Opacity changes:

- Change only the tint alpha at composite time.
- Do not regenerate the blur cache.

Corner radius changes:

- Update only the draw mesh or shape.

Border changes:

- Update only the stroke.

Theme changes:

- Update tint, border, foreground and so on.
- Reuse the blur textures if the wallpaper is the same.

## 18. What egui_glass Is Responsible For

Glass Material processing is gathered into egui_glass.

Suggested module layout:

```text
egui_glass/
└── src/
    ├── lib.rs
    ├── material.rs
    ├── theme.rs
    ├── background.rs
    ├── blur.rs
    ├── cache.rs
    ├── mesh.rs
    ├── frost.rs
    └── window.rs
```

Module responsibilities:

| Module     | Responsibility                       |
| ---------- | ------------------------------------ |
| material   | GlassMaterial definition and blending |
| theme      | Material settings and theme linkage  |
| background | Wallpaper and coordinate transforms  |
| blur       | Image blurring                       |
| cache      | Blur texture management              |
| mesh       | Rounded textured drawing             |
| frost      | Shared menu and tooltip drawing      |
| window     | GlassWindow integration              |

Reuse existing egui_glass modules that already cover these.

There is no need to force a reorganization into this layout.

### 18.1 What the Application Is Responsible For

The moon_gui side handles:

- UI layout
- Command handling
- Widget state
- The theme settings UI
- Wallpaper selection
- Which kind of Glass Material to use

Image blurring, the texture cache, UV calculation and the like are not reimplemented in each UI module.

## 19. Performance

### 19.1 Don'ts

Avoid:

- Gaussian-blurring the whole wallpaper every frame.
- Generating a blur texture per widget.
- Regenerating the blur texture on hover.
- Regenerating the blur cache just because a window moved.
- Holding duplicate textures with identical contents.
- Calling `Context::load_texture` every frame.
- Needless GPU-to-CPU readback.
- Letting the cache grow without bound.
- Requesting repaints continuously while idle.

### 19.2 Asynchronous Processing

If blurring a high-resolution wallpaper stalls the UI, move the CPU image processing to a worker thread.

```text
UI Thread
    |
    +-- Blur Request
           |
           v
       Worker Thread
           |
           v
       Blurred Image
           |
           v
       Texture Upload
```

When it finishes, use `Context::request_repaint` to update the drawing.

When the wallpaper changes several times in a row, a stale result must not overwrite the latest wallpaper.

Tell results apart with something like an update generation.

## 20. Fallback

The UI must still draw correctly when:

- No wallpaper is set.
- The wallpaper failed to load.
- The blur texture has not been generated.
- Blurring is still in progress.
- A texture became invalid.
- The glass effect is disabled.

The fallback uses the theme's normal background color or a translucent tint.

Never leave text or widgets invisible.

Turning the glass effect on or off must not change the UI layout.

## 21. Future GPU Backdrop Blur

Keep the structure open to extending Wallpaper Sampling into GPU Backdrop Blur.

```rust
pub enum GlassBackgroundMode {
    Wallpaper,
    Backdrop,
    Solid,
}
```

Wallpaper:

- Uses the cached wallpaper.

Backdrop:

- Captures the rendered background on the GPU.
- Runs downsampling and blur passes.
- Composites the blurred background into the glass area.

Solid:

- Draws the theme background color, without blur.

Material settings and application UI code depend as little as possible on how the background is obtained.

### 21.1 Notes for a GPU Implementation

- Do not sample the render target currently being drawn to.
- Use ping-pong textures where needed.
- Keep the blur pass and the composite pass separate.
- Use one texture format and color space throughout.
- Do not include the glass itself or the foreground in the captured background.
- Define the draw order when several glass areas overlap.
- Leave sampling margin equal to the blur radius.
- Avoid GPU-to-CPU readback.

An egui_wgpu paint callback alone does not give you a backdrop blur automatically.

Extend the renderer where needed to control background capture and draw order.

## 22. Readability and Design Principles

The point of glassmorphism is not to make the UI overly transparent.

Keep to these principles:

- Text readability comes first.
- Panels use a weak Glass Material.
- Windows use a stronger Glass Material than panels.
- Menus are more separated from the background than windows.
- Tooltips show short information clearly.
- The UI stays usable whether the background image is light or dark.
- Never blur the foreground content.
- Do not add needless glow or gradients.
- Keep icons recognizable.
- Do not turn existing toolbars and menu bars into glass unconditionally.
- Express the UI's hierarchy through differences in material.

## 23. Verification Checklist

- The wallpaper and the glass areas line up.
- The background UV does not drift when a window moves.
- The background does not stretch unnaturally when a window is resized.
- The coordinate transform is right for Cover / Contain / Stretch.
- Glass areas do not shift when the DPI changes.
- The background does not spill outside rounded corners.
- Panel, window and menu blur strengths are distinguishable.
- Menus and submenus share the same material.
- Tooltips share the same material.
- Background and foreground are drawn in the right order.
- egui's standard frame does not cause a double background.
- Readability holds in both the dark and light themes.
- Hovered and active states are clearly distinguishable.
- Only the caches that need it are updated when blur settings change.
- Changing opacity does not regenerate the blur cache.
- Old textures are freed properly when the wallpaper changes.
- The UI does not stall for long even with a high-resolution wallpaper.
- Drawing works with no wallpaper set.
- The UI is usable with the glass effect disabled.
- No needless repaints happen while idle.
- The existing GlassWindow and colored toolbar look intact.

## 24. Summary of the Approach

For now, Wallpaper Sampling is the default.

The background image is blurred ahead of time and cached, and each glass area is drawn with the UVs matching its screen coordinates.

Compositing tint, border, shadow and foreground content on top gives cheap glassmorphism in egui.

Glass Material processing is gathered into egui_glass.

Panels, windows, menus and tooltips share one drawing mechanism while each has its own material settings.

If this is later extended to GPU Backdrop Blur, the existing material settings and the application's UI structure are kept as far as possible.
