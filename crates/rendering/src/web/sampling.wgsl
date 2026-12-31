// Player planes are aligned at colour page + 3. Unmasked RGB is untouched.
fn owner_texel(original: vec4<f32>, uv: vec2<f32>, page: i32, owner: vec4<f32>) -> vec4<f32> {
    var base = original;
    if owner.a == 0.0 { return base; }
    let mask = floor(textureSampleLevel(sprite_atlas, sprite_sampler, uv, select(page + 1, page + 3, page < 5), 0.0) * 255.0 + 0.5);
    if mask.g == 0.0 { return base; }
    let foreground = mask.g * 255.0;
    let background = mask.b * (255.0 - mask.g);
    let ramp = floor(floor(owner.rgb * 255.0 + 0.5) * (0.65 + min(mask.r, 7.0) / 7.0 * 0.35));
    base = vec4<f32>(floor((ramp * foreground + floor(base.rgb * 255.0 + 0.5) * background) / (foreground + background) + 0.5) / 255.0, base.a);
    return base;
}

fn owner_sample(uv: vec2<f32>, page: i32, owner: vec4<f32>) -> vec4<f32> {
    return owner_texel(textureSampleLevel(sprite_atlas, sprite_sampler, uv, page, 0.0), uv, page, owner);
}

// Object-sprite box average: four quantized nearest taps inside the pixel
// footprint, matching the terrain kernel and clamped to the
// sampled rectangle so atlas neighbours never bleed. Alpha below zero
// signals "no average available; keep the nearest centre".
fn box_average(uv: vec2<f32>, page: i32, rect: vec4<f32>, dx: vec2<f32>, dy: vec2<f32>, owner: vec4<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(sprite_atlas));
    let px = dx * size;
    let py = dy * size;
    let footprint = max(dot(px, px), dot(py, py));
    let bounded = all(abs(rect) <= vec4<f32>(3.402823e38)) && all(abs(uv) <= vec2<f32>(3.402823e38))
        && all(abs(dx) <= vec2<f32>(3.402823e38)) && all(abs(dy) <= vec2<f32>(3.402823e38))
        && footprint > 1.5625 && footprint <= 3.402823e38;
    if !bounded { return vec4<f32>(-1.0); }
    // Mirrored sprites carry a negative uv span, so order the corners.
    let lo = min(rect.xy, rect.xy + rect.zw) + 0.5 / size;
    let hi = max(rect.xy, rect.xy + rect.zw) - 0.5 / size;
    var sum = vec4<f32>(0.0);
    for (var i = 0u; i < 4u; i++) {
        let sx = select(-1.0, 1.0, (i & 2u) != 0u);
        let sy = select(-1.0, 1.0, (i & 1u) != 0u);
        let tap = floor(owner_sample(clamp(uv + 0.25 * (sx * dx + sy * dy), lo, hi), page, owner) * 255.0 + 0.5);
        sum += vec4<f32>(tap.rgb * tap.a, tap.a);
    }
    if sum.a == 0.0 { return vec4<f32>(-1.0); }
    return vec4<f32>(floor(sum.rgb / sum.a + 0.5) / 255.0, floor(sum.a / 4.0 + 0.5) / 255.0);
}

fn terrain_sample(uv: vec2<f32>, page: u32, rect: vec4<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec4<f32> {
    var center = textureSampleLevel(sprite_atlas, sprite_sampler, uv, i32(page), 0.0);
    let size = vec2<f32>(textureDimensions(sprite_atlas));
    let extent = rect.zw * size;
    let local = (uv - rect.xy - 0.5 / size) / max(rect.zw - 1.0 / size, 1.0 / size) - 0.5;
    let distance = abs(local.x) + abs(local.y);
    let diamond = abs(extent.x - 2.0 * extent.y + 1.0) <= 1.0;
    if center.a == 0.0 && diamond && min(extent.x, extent.y) > 2.0 && distance >= 0.47 && distance <= 0.50001 {
        let inward = mix(uv, rect.xy + rect.zw * 0.5, 2.0 / min(extent.x, extent.y));
        center = textureSampleLevel(sprite_atlas, sprite_sampler, inward, i32(page), 0.0);
    }
    let px = dx * size;
    let py = dy * size;
    let footprint = max(dot(px, px), dot(py, py));
    if !(all(abs(rect) <= vec4<f32>(3.402823e38)) && all(abs(uv) <= vec2<f32>(3.402823e38)) && all(abs(dx) <= vec2<f32>(3.402823e38)) && all(abs(dy) <= vec2<f32>(3.402823e38)) && footprint > 1.5625 && footprint <= 3.402823e38) { return center; }
    let lo = rect.xy + 0.5 / size;
    let hi = lo + max(rect.zw - 1.0 / size, vec2<f32>(0.0));
    var sum = vec4<f32>(0.0);
    for (var i = 0u; i < 4u; i++) {
        let sx = select(-1.0, 1.0, (i & 2u) != 0u);
        let sy = select(-1.0, 1.0, (i & 1u) != 0u);
        let tap = floor(textureSampleLevel(sprite_atlas, sprite_sampler, clamp(uv + 0.25 * (sx * dx + sy * dy), lo, hi), i32(page), 0.0) * 255.0 + 0.5);
        sum += vec4<f32>(tap.rgb * tap.a, tap.a);
    }
    if sum.a == 0.0 { return center; }
    return vec4<f32>(floor(sum.rgb / sum.a + 0.5) / 255.0, center.a);
}


fn tiled_layer(header: vec4<f32>, tile: vec2<i32>, local: vec2<f32>, gx: vec2<f32>, gy: vec2<f32>) -> Layer {
    let columns = u32(header.z);
    let rows = u32(header.w);
    var at_local=local;var at_gx=gx;var at_gy=gy;
    let hash = bitcast<u32>(tile.x) * 7u + bitcast<u32>(tile.y) * 13u;
    var index = select(hash, ~hash + 1u, hash > 2147483648u) % u32(max(header.y, 1.0));
    if (columns & 32768u) != 0u {
        let grid=vec2<u32>(columns & 31u,rows & 31u);
        let period=vec2<u32>((columns >> 5u) & 511u,(rows >> 5u) & 511u);
        let scale=vec2<f32>(grid)/vec2<f32>(period);
        let inside=vec2<f32>(local.x+local.y-0.5,local.y-local.x+0.5);
        let p=(vec2<f32>(vec2<u32>(wrap(tile.x,period.x),wrap(tile.y,period.y)))+inside)*scale;
        let cell=vec2<u32>(floor(p)) % grid;
        index=cell.y*grid.x+cell.x;at_local=fract(p);
        at_gx=vec2<f32>(gx.x+gx.y,gx.y-gx.x)*scale;
        at_gy=vec2<f32>(gy.x+gy.y,gy.y-gy.x)*scale;
    } else if columns > 0u && rows > 0u {
        index = wrap(tile.x, columns) * rows + (rows - wrap(tile.y, rows)) % rows;
    }
    let entry = u32(header.x) + 2u * index;
    let a = directory(entry);
    let b = directory(entry + 1u);
    let high = u32(b.z);
    let size = vec2<f32>(textureDimensions(sprite_atlas));
    var layer: Layer;
    layer.rect = vec4<f32>(a.x + a.y * 256.0, a.z + a.w * 256.0, b.x + f32(high & 15u) * 256.0, b.y + f32(high >> 4u) * 256.0) / size.xyxy;
    layer.page = u32(b.w);
    let span = max(layer.rect.zw - 1.0 / size, vec2<f32>(0.0));
    layer.uv = layer.rect.xy + 0.5 / size + at_local * span;
    layer.dx = at_gx * span;
    layer.dy = at_gy * span;
    return layer;
}


// Distance to the nearest centre or outgoing half segment in tile units.
// Outside the road tile a diagonal crosses the nearest corner of this tile.
fn road_cover(bits: u32, p: vec2<f32>, tile: vec2<i32>) -> vec2<f32> {
    let a = abs(p);
    let sx = select(0u, 1u, p.x < 0.0);
    let sy = select(0u, 1u, p.y < 0.0);
    let centre = (bits & 1u) != 0u;
    var d = select(1.0, length(p), centre);
    if (bits & (2u << sx)) != 0u { d = min(d, a.y); }
    if (bits & (8u << sy)) != 0u { d = min(d, a.x); }
    if centre {
        if (bits & select(32u, 256u, p.x + p.y < 0.0)) != 0u { d = min(d, 0.70710678 * abs(p.x - p.y)); }
        if (bits & select(128u, 64u, p.x - p.y < 0.0)) != 0u { d = min(d, 0.70710678 * abs(p.x + p.y)); }
    } else if (bits & (32u << (sx + sy * 2u))) != 0u {
        d = 0.70710678 * (1.0 - a.x - a.y);
    }
    // Three triangle waves with integer cycles per 16 tiles. Stay continuous
    // across tiles without pulling ground blending into the ordinary shader.
    let q = (vec2<f32>(tile & vec2<i32>(15)) + p + vec2<f32>(0.5)) / 16.0;
    let phase = q.x * vec3<f32>(59.0, -35.0, 29.0) + q.y * vec3<f32>(21.0, 69.0, -51.0);
    let verge = dot(abs(fract(phase) - vec3<f32>(0.5)), vec3<f32>(1.0, 0.6, 0.4));
    let square = (bits & 31u) == 31u;
    if square { d = min(d, length(p) - 0.14); }
    let cover = 1.0 - smoothstep(0.255, 0.35, d + 0.095 * verge * verge);
    let rut = 0.21 * (1.0 - smoothstep(0.012, 0.062, abs(d - 0.14)));
    return vec2<f32>(cover, select(rut, 0.0, square));
}

// World coordinates repeat only after 32 complete tiles. Keep the fractional
// part separate until the integer origin has wrapped, even on very large maps.
fn margin(tile: vec2<i32>, inside: vec2<f32>) -> f32 {
    let q = (vec2<f32>(tile & vec2<i32>(31)) + inside) / 32.0;
    let phase = q.x * vec3<f32>(11.0, 43.0, -91.0) + q.y * vec3<f32>(-17.0, 29.0, 137.0);
    return dot(abs(fract(phase) - vec3<f32>(0.5)), vec3<f32>(1.0, 0.6, 0.4)) - 0.5;
}
fn soil(word: u32, p: vec2<f32>, ripple: f32) -> f32 {
    let side = f32((word >> 8u) & 63u);
    let edges = (vec4<u32>(word) & vec4<u32>(16u, 32u, 64u, 128u)) != vec4<u32>(0u);
    let d = select(vec4<f32>(1.0), vec4<f32>(p.x, side-p.x, p.y, side-p.y), edges);
    return 1.0 - smoothstep(0.0, 0.18 + 0.30 * ripple, min(min(d.x, d.y), min(d.z, d.w)));
}

fn terrain_uv(mode: u32, corner: u32) -> vec2<f32> {
    switch mode {
        case 0u: {
            if corner == 0u { return vec2<f32>(0.5, 0.0); }
            if corner == 1u { return vec2<f32>(1.0, 0.5); }
            return vec2<f32>(0.5, 1.0);
        }
        case 1u: {
            if corner == 0u { return vec2<f32>(0.5, 0.0); }
            if corner == 1u { return vec2<f32>(0.5, 1.0); }
            return vec2<f32>(0.0, 0.5);
        }
        case 2u: {
            if corner == 0u { return vec2<f32>(0.5, 0.0); }
            if corner == 1u { return vec2<f32>(1.0, 0.5); }
            return vec2<f32>(0.0, 0.5);
        }
        case 3u: {
            if corner == 0u { return vec2<f32>(1.0, 0.5); }
            if corner == 1u { return vec2<f32>(0.5, 1.0); }
            return vec2<f32>(0.0, 0.5);
        }
        case 4u: {
            if corner == 0u { return vec2<f32>(0.3, 0.3); }
            if corner == 1u { return vec2<f32>(0.7, 0.3); }
            return vec2<f32>(0.7, 0.7);
        }
        case 5u: {
            if corner == 0u { return vec2<f32>(0.3, 0.3); }
            if corner == 1u { return vec2<f32>(0.7, 0.7); }
            return vec2<f32>(0.3, 0.7);
        }
        default: { return vec2<f32>(0.0, 0.0); }
    }
}
fn terrain_atlas_uv(rect: vec4<f32>, local: vec2<f32>) -> vec2<f32> {
    let pixel = vec2<f32>(1.0) / vec2<f32>(textureDimensions(sprite_atlas));
    return rect.xy + pixel * 0.5 + local * max(rect.zw - pixel, vec2<f32>(0.0));
}

fn coast_basis(t: f32) -> vec3<f32> {
    return vec3<f32>(0.5 * (1.0-t) * (1.0-t), 0.5 + t * (1.0-t), 0.5 * t * t);
}
fn coast_row(word: u32, w: vec3<f32>) -> vec2<f32> {
    let cells = vec3<u32>(word, word >> 8u, word >> 16u);
    let wet = cells & vec3<u32>(15u);
    let depth = (cells >> vec3<u32>(4u)) & vec3<u32>(15u);
    return vec2<f32>(dot(w, vec3<f32>(wet)), dot(w, vec3<f32>(depth)));
}
fn coast_sample(layer: Layer) -> vec4<f32> {
    return terrain_sample(layer.uv, layer.page, layer.rect, layer.dx, layer.dy);
}
fn coast_mask(bits: u32, u: vec3<f32>, v: vec3<f32>) -> f32 {
    let rows = vec3<u32>(bits, bits >> 3u, bits >> 6u);
    let shares = u.x * vec3<f32>(rows & vec3<u32>(1u))
        + u.y * vec3<f32>((rows >> vec3<u32>(1u)) & vec3<u32>(1u))
        + u.z * vec3<f32>((rows >> vec3<u32>(2u)) & vec3<u32>(1u));
    return dot(v, shares);
}
fn coast(in: VertexOutput, tile: vec2<i32>, inside: vec2<f32>, local: vec2<f32>, gx: vec2<f32>, gy: vec2<f32>, ground: vec4<f32>) -> vec4<f32> {
    let overlay = in.bank.w > 0.0;
    let rows = select(in.rect3, in.bank, overlay);
    let u = coast_basis(in.uv.x);
    let v = coast_basis(in.uv.y);
    let field = (v.x * coast_row(u32(rows.x), u) + v.y * coast_row(u32(rows.y), u)
        + v.z * coast_row(u32(rows.z), u)) / 15.0;
    if overlay && field.x <= 0.08 { return ground; }
    let p = (vec2<f32>(tile & vec2<i32>(63)) + inside) * 0.09817477;
    let swell = sin(p.x * vec3<f32>(5.0,-3.0,13.0) + p.y * vec3<f32>(2.0,7.0,-5.0));
    let reach = smoothstep(0.0, 0.3, min(field.x,1.0-field.x));
    let level = field.x + reach * dot(swell, vec3<f32>(0.071,0.047,0.021));
    let wet = smoothstep(0.16 + 0.07*swell.y, 0.46, level);
    let sea = smoothstep(0.42, 0.69 + 0.08*swell.x, level);
    let depth = field.y * smoothstep(0.62, 0.96, level);
    let middle = smoothstep(0.01,0.5333333,depth);
    let deep = smoothstep(0.5333333,0.99,depth);
    var masks = u32(rows.w) | ((in.pages.z >> 16u) << 24u);
    if overlay {
        let bits = u32(rows.w) - 1u;
        masks = (bits & 511u) | ((bits >> 9u) << 18u);
    }
    // Form the coefficients before sampling. The atlas indirection and
    // filter then have one call site for the whole coast, including fords.
    var sand = 1.0;
    var pale = 0.0;
    if sea < 1.0 {
        if masks >> 18u != 0u {
            pale = smoothstep(0.15,0.85,coast_mask(masks >> 18u,u,v));
        }
        let dry = in.pages.z & 255u;
        if overlay {
            sand = smoothstep(0.14,0.24,field.x);
        } else if dry != 2u {
            sand = smoothstep(0.12,0.32,field.x);
            let ripple = margin(tile,inside);
            if dry == 17u || dry == 19u {
                sand = max(sand,soil(masks >> 9u,in.uv,ripple));
            } else {
                let amount = coast_mask(masks >> 9u,u,v) + 0.19 * ripple;
                sand = max(sand,1.0-smoothstep(0.20,0.80,amount));
            }
        }
    }
    let land = mix(vec4<f32>(1.0),vec4<f32>(0.76,0.80,0.86,1.0),wet) * (1.0-sea);
    let shallow = sea * (1.0-middle);
    let ford = shallow * coast_mask(masks & 511u,u,v);
    let clear_water = shallow - ford;
    let wash = 1.0 - smoothstep(0.56,0.94,level);
    var colour = vec4<f32>(0.085,0.13,0.065,0.0) * (wash * clear_water);
    if overlay { colour += ground * land * (1.0-sand); }
    let first = select(0u,3u,sea == 1.0 && ford == 0.0);
    let limit = select(select(3u,5u,sea > 0.0),select(6u,7u,deep > 0.0),middle > 0.0);
    for (var i = first; i < limit; i++) {
        var material = 2u;
        var weight: vec4<f32>;
        switch i {
            case 0u: { weight = land * (sand * (1.0-pale)) + vec4<f32>(0.15*ford); }
            case 1u: { material = 3u; weight = land * (sand*pale); }
            case 2u: {
                if !overlay { weight = land * (1.0-sand); }
            }
            case 3u: { material = 10u; weight = vec4<f32>(clear_water); }
            case 4u: { material = 12u; weight = vec4<f32>(0.85*ford); }
            case 5u: { material = 5u; weight = vec4<f32>(sea*(middle-deep)); }
            default: { material = 11u; weight = vec4<f32>(sea*deep); }
        }
        if weight.a <= 0.0 { continue; }
        var header = in.rect;
        if i != 2u { header = sheet(material); }
        colour += coast_sample(tiled_layer(header,tile,local,gx,gy)) * weight;
    }
    if abs(level - 0.5) < 0.05 {
        let grit = margin(tile,inside);
        let crest = 1.0 - smoothstep(0.003,0.019,abs(level-0.50+0.013*grit));
        let foam = crest * clamp(0.23 + 1.90*grit + 0.22*swell.z,0.0,0.85);
        colour = vec4<f32>(mix(colour.rgb,vec3<f32>(0.99,0.98,0.89),foam),colour.a);
    }
    return colour;
}
