// R8Uint: bit 0 is tall-object coverage, bit 1 is hovered-body coverage.
// The contour pass reads it after that attachment has finished, reusing depth.
@group(1) @binding(0) var occluder_mask: texture_2d<u32>;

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
    return WorldFragment(color, select(0u, 1u, tall) | select(0u, 2u, hovered));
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
// A hidden unit is outlined only when at least half of its body is behind
// something tall, so that a sail or a head behind a roof gets no lines.
fn mostly_hidden(sprite: Sprite) -> bool {
    let screen = vec2<f32>(textureDimensions(occluder_mask));
    let atlas = vec2<f32>(textureDimensions(sprite_atlas));
    var body = 0u;
    var covered = 0u;
    for (var i = 0u; i < 36u; i++) {
        let t = (vec2<f32>(f32(i % 6u), f32(i / 6u)) + 0.5) / 6.0;
        let uv = sprite.uv.xy + t * sprite.uv.zw;
        if textureLoad(sprite_atlas, vec2<i32>(uv * atlas), i32(sprite.pages.x), 0).a < 0.8 { continue; }
        let ndc = sprite.position + (vec2<f32>(t.x, 1.0 - t.y) * 2.0 - 1.0) * sprite.radius;
        let at = (ndc * vec2<f32>(0.5, -0.5) + 0.5) * screen;
        if any(at < vec2<f32>(0.0)) || any(at >= screen) { continue; }
        body++;
        covered += textureLoad(occluder_mask, vec2<i32>(at), 0).r & 1u;
    }
    return body > 0u && covered * 2u >= body;
}
@vertex
fn vs_hidden_unit(@builtin(vertex_index) vertex: u32, input: InstanceInput) -> VertexOutput {
    let sprite = instance_sprite(input);
    if sprite.color.w >= 0.0 && (sprite.pages.w & 8u) != 0u && mostly_hidden(sprite) {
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
fn edge_alpha(in: VertexOutput, step_x: vec2<f32>, step_y: vec2<f32>, width: f32) -> f32 {
    let dx = step_x * width;
    let dy = step_y * width;
    let x = min(contour_alpha(in.uv - dx, in.rect, in.pages.x), contour_alpha(in.uv + dx, in.rect, in.pages.x));
    let y = min(contour_alpha(in.uv - dy, in.rect, in.pages.x), contour_alpha(in.uv + dy, in.rect, in.pages.x));
    return 1.0 - min(x, y);
}
@fragment
fn fs_unit_contour(in: VertexOutput) -> @location(0) vec4<f32> {
    let dx = dpdx(in.uv);
    let dy = dpdy(in.uv);
    let mask = textureLoad(occluder_mask, vec2<i32>(in.clip.xy), 0).r;
    // Only the final visible body may receive a hover rim. Shadows, holes,
    // nearer objects and fog remain governed by the world coverage pass.
    if contour_alpha(in.uv, in.rect, in.pages.x) < 0.8 || (mask & 2u) == 0u { discard; }
    var opacity = edge_alpha(in, dx, dy, 1.25) * 0.65;
    if (in.pages.w & 32u) != 0u {
        opacity = edge_alpha(in, dx, dy, 1.25) * 0.4 + edge_alpha(in, dx, dy, 3.0) * 0.22 + edge_alpha(in, dx, dy, 5.0) * 0.12;
    }
    if opacity <= 0.01 { discard; }
    return vec4<f32>(1.0, 0.88, 0.55, opacity);
}
// Hidden units: every body goes into one layer, so that a crowd gets one
// outline around it, however many stand behind the wood.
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
// The colour of the group at a pixel, or nothing. Small gaps between bodies
// count as inside: a pixel with a body on both sides of it belongs to the group.
fn layer_colour(texel: vec2<i32>) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(screen_layer));
    return textureLoad(screen_layer, clamp(texel, vec2<i32>(0), size - 1), 0);
}
fn towards(texel: vec2<i32>, step: vec2<i32>) -> vec4<f32> {
    for (var i = 1; i <= 3; i++) {
        let found = layer_colour(texel + step * i);
        if found.a >= 0.5 { return found; }
    }
    return vec4<f32>(0.0);
}
fn group_colour(texel: vec2<i32>) -> vec4<f32> {
    let here = layer_colour(texel);
    if here.a >= 0.5 { return here; }
    let axes = array<vec2<i32>, 4>(vec2<i32>(2, 0), vec2<i32>(0, 2), vec2<i32>(2, 2), vec2<i32>(2, -2));
    for (var i = 0; i < 4; i++) {
        let one = towards(texel, axes[i]);
        if one.a >= 0.5 && towards(texel, -axes[i]).a >= 0.5 { return one; }
    }
    return vec4<f32>(0.0);
}
// A thin line round the hidden part, over the occluder only; no fill.
@fragment
fn fs_outline(in: Screen) -> @location(0) vec4<f32> {
    let texel = vec2<i32>(in.clip.xy);
    if (textureLoad(outline_mask, texel, 0).r & 1u) == 0u { discard; }
    let found = group_colour(texel);
    if found.a < 0.5 { discard; }
    let size = textureDimensions(screen_layer);
    let reach = select(1, 2, size.x * size.y > 1048576u);
    if group_colour(texel - vec2<i32>(reach, 0)).a >= 0.5 && group_colour(texel + vec2<i32>(reach, 0)).a >= 0.5
        && group_colour(texel - vec2<i32>(0, reach)).a >= 0.5 && group_colour(texel + vec2<i32>(0, reach)).a >= 0.5 {
        discard;
    }
    return vec4<f32>(found.rgb, 0.65);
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
