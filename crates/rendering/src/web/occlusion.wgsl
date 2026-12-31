// R8Uint: bit 0 is tall-object coverage, bit 1 is hovered-body coverage, bit 2
// asks for the wider hover glow. The outline pass reads it afterwards.
struct WorldFragment {
    @location(0) color: vec4<f32>,
    @location(1) occluder: u32,
};
// Same seven attributes and 112-byte packet as the WebGL2 instance stream.
struct InstanceInput {
    @location(0) position_radius: vec4<f32>,
    @location(1) color: vec4<f32>,
    @location(2) uv: vec4<f32>,
    @location(3) depths: vec4<f32>,
    @location(4) blend0: vec4<f32>,
    @location(5) blend1: vec4<f32>,
    @location(6) pages: vec4<u32>,
};
fn instance_sprite(input: InstanceInput) -> Sprite {
    return Sprite(input.position_radius.xy, input.position_radius.zw, input.color,
        input.uv, input.depths, array<vec4<f32>, 2>(input.blend0, input.blend1), input.pages);
}
@vertex
fn vs_main(@builtin(vertex_index) vertex: u32, input: InstanceInput) -> VertexOutput {
    return sprite_vertex(vertex, instance_sprite(input));
}
@fragment
fn fs_main(in: VertexOutput) -> WorldFragment {
    let color = world_colour(in);
    let tall = in.solid == 0u && (in.pages.w & 4u) != 0u && color.a >= 0.8;
    let hovered = in.solid == 0u && (in.pages.w & 48u) != 0u && color.a >= 0.8;
    let glow = hovered && (in.pages.w & 32u) != 0u;
    return WorldFragment(color, select(0u, 1u, tall) | select(0u, 2u, hovered) | select(0u, 4u, glow));
}
@vertex
fn vs_unit_contour(@builtin(vertex_index) vertex: u32, input: InstanceInput) -> VertexOutput {
    let sprite = instance_sprite(input);
    if sprite.color.w >= 0.0 && (sprite.pages.w & 56u) != 0u {
        return sprite_vertex(vertex, sprite);
    }
    var out: VertexOutput;
    out.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    return out;
}
fn contour_alpha(uv: vec2<f32>, rect: vec4<f32>, page: u32) -> f32 {
    let lo = min(rect.xy, rect.xy + rect.zw);
    let hi = max(rect.xy, rect.xy + rect.zw);
    if any(uv < lo) || any(uv >= hi) { return 0.0; }
    return textureSampleLevel(sprite_atlas, sprite_sampler, uv, i32(page), 0.0).a;
}
// Hidden units: every body goes into one layer, so that a crowd gets one
// outline around it and one faint fill, however many stand behind the wood.
@fragment
fn fs_silhouette(in: VertexOutput) -> @location(0) vec4<f32> {
    if contour_alpha(in.uv, in.rect, in.pages.x) < 0.8 { discard; }
    return vec4<f32>(in.rect2.rgb, 1.0);
}
struct Screen {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};
@vertex
fn vs_screen(@builtin(vertex_index) vertex: u32) -> Screen {
    let corner = vec2<f32>(f32((vertex << 1u) & 2u), f32(vertex & 2u));
    return Screen(vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0), vec2<f32>(corner.x, 1.0 - corner.y));
}
@group(0) @binding(3) var screen_layer: texture_2d<f32>;
@group(0) @binding(4) var outline_mask: texture_2d<u32>;
fn layer_alpha(texel: vec2<i32>) -> f32 {
    let size = vec2<i32>(textureDimensions(screen_layer));
    return textureLoad(screen_layer, clamp(texel, vec2<i32>(0), size - 1), 0).a;
}
// How much the hovered body ends within `reach` pixels of this one.
fn rim(texel: vec2<i32>, reach: i32) -> f32 {
    let inside = textureLoad(outline_mask, texel - vec2<i32>(reach, 0), 0).r
        & textureLoad(outline_mask, texel + vec2<i32>(reach, 0), 0).r
        & textureLoad(outline_mask, texel - vec2<i32>(0, reach), 0).r
        & textureLoad(outline_mask, texel + vec2<i32>(0, reach), 0).r;
    return select(1.0, 0.0, (inside & 2u) != 0u);
}
// One pass paints the hover rim on the visible body and, where something tall
// is in front, the outline and fill of the hidden units.
@fragment
fn fs_outline(in: Screen) -> @location(0) vec4<f32> {
    let texel = vec2<i32>(in.clip.xy);
    let mask = textureLoad(outline_mask, texel, 0).r;
    if (mask & 2u) != 0u {
        var opacity = rim(texel, 1) * 0.65;
        if (mask & 4u) != 0u {
            opacity = rim(texel, 1) * 0.4 + rim(texel, 3) * 0.22 + rim(texel, 5) * 0.12;
        }
        if opacity > 0.01 { return vec4<f32>(1.0, 0.88, 0.55, opacity); }
    }
    let centre = textureLoad(screen_layer, texel, 0);
    if centre.a < 0.5 || (mask & 1u) == 0u { discard; }
    let size = textureDimensions(screen_layer);
    let reach = select(1, 2, size.x * size.y > 1048576u);
    let around = min(min(layer_alpha(texel - vec2<i32>(reach, 0)), layer_alpha(texel + vec2<i32>(reach, 0))),
        min(layer_alpha(texel - vec2<i32>(0, reach)), layer_alpha(texel + vec2<i32>(0, reach))));
    return vec4<f32>(centre.rgb, select(0.22, 1.0, around < 0.5));
}
// The strongest shadow over each pixel was gathered; lay it once, smoothed.
@fragment
fn fs_shadow_layer(in: Screen) -> WorldFragment {
    let point = in.uv * vec2<f32>(textureDimensions(screen_layer)) - 0.5;
    let low = vec2<i32>(floor(point));
    let between = fract(point);
    let top = mix(layer_alpha(low), layer_alpha(low + vec2<i32>(1, 0)), between.x);
    let bottom = mix(layer_alpha(low + vec2<i32>(0, 1)), layer_alpha(low + vec2<i32>(1, 1)), between.x);
    // The darkest core keeps a little over 40 % of the light.
    let alpha = min(mix(top, bottom, between.y), 0.58);
    if alpha <= 0.0 { discard; }
    return WorldFragment(vec4<f32>(0.0, 0.0, 0.0, alpha), 0u);
}
@fragment
fn fs_gather_shadow(in: VertexOutput) -> @location(0) vec4<f32> {
    return world_colour(in);
}
