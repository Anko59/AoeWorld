const FRAGMENT = `#version 300 es
precision highp float;
precision highp int;
uniform highp sampler2DArray atlas;
in vec4 vColor;
in vec2 vUv;
in vec2 vUv2, vUv3;
in vec3 vWeights;
flat in uint vSolid;
flat in uint vTint;
flat in uvec4 vPages;
flat in vec4 vRect;
flat in vec4 vRect2;
flat in vec4 vRect3;
in float vShade;
in float vFog;
flat in vec4 vBank;
out vec4 result;
// Coverage reuses the alpha/discard rules and has no colour attachment.
const bool coverageOnly = false;
vec4 ownerSample(vec2 uv, uint page) {
    vec4 base = textureLod(atlas, vec3(uv, float(page)), 0.0);
    if (coverageOnly || (vPages.w & 64u) == 0u) return base;
    vec4 mask = floor(textureLod(atlas, vec3(uv, float(page < 5u ? page + 3u : page + 1u)), 0.0) * 255.0 + .5);
    if (mask.g == 0.0) return base;
    float foreground = mask.g * 255.0, background = mask.b * (255.0 - mask.g);
    vec3 ramp = floor(floor(vRect3.rgb * 255.0 + .5) * (.65 + min(mask.r, 7.0) / 7.0 * .35));
    base.rgb = floor((ramp * foreground + floor(base.rgb * 255.0 + .5) * background) / (foreground + background) + .5) / 255.0;
    return base;
}
vec4 boxAverage(vec2 uv, uint page, vec4 rect, vec2 dx, vec2 dy) {
    vec2 size = vec2(textureSize(atlas, 0).xy);
    vec2 px = dx * size, py = dy * size;
    float footprint = max(dot(px,px), dot(py,py));
    bool bounded = all(lessThanEqual(abs(rect), vec4(3.402823e38))) && all(lessThanEqual(abs(uv), vec2(3.402823e38)))
        && all(lessThanEqual(abs(dx), vec2(3.402823e38))) && all(lessThanEqual(abs(dy), vec2(3.402823e38)))
        && footprint > 1.5625 && footprint <= 3.402823e38;
    if (!bounded) return vec4(-1.0);
    vec2 lo = min(rect.xy, rect.xy + rect.zw) + .5 / size;
    vec2 hi = max(rect.xy, rect.xy + rect.zw) - .5 / size;
    vec4 sum = vec4(0);
    for (int i=0; i<4; i++) {
        float sx = (i & 2) != 0 ? 1.0 : -1.0, sy = (i & 1) != 0 ? 1.0 : -1.0;
        vec4 tap = floor(ownerSample(clamp(uv + .25 * (sx * dx + sy * dy), lo, hi), page) * 255.0 + .5);
        sum += vec4(tap.rgb * tap.a, tap.a);
    }
    if (sum.a == 0.0) return vec4(-1.0);
    return vec4(floor(sum.rgb / sum.a + .5) / 255.0, floor(sum.a / 4.0 + .5) / 255.0);
}
vec4 terrainSample(vec2 uv, uint page, vec4 rect, vec2 dx, vec2 dy) {
    vec4 center = textureLod(atlas, vec3(uv, float(page)), 0.0);
    vec2 size = vec2(textureSize(atlas, 0).xy);
    vec2 extent = rect.zw * size;
    vec2 local = (uv - rect.xy - .5 / size) / max(rect.zw - 1.0 / size, 1.0 / size) - .5;
    float distance = abs(local.x) + abs(local.y);
    bool diamond = abs(extent.x - 2.0 * extent.y + 1.0) <= 1.0;
    if (center.a == 0.0 && diamond && min(extent.x, extent.y) > 2.0 && distance >= .47 && distance <= .50001) {
        vec2 inward = mix(uv, rect.xy + rect.zw * .5, 2.0 / min(extent.x, extent.y));
        center = textureLod(atlas, vec3(inward, float(page)), 0.0);
    }
    // The terrain filter preserves the repaired centre alpha exactly.
    if (coverageOnly) return center;
    vec2 px = dx * size, py = dy * size;
    float footprint = max(dot(px,px), dot(py,py));
    if (!(all(lessThanEqual(abs(rect),vec4(3.402823e38))) && all(lessThanEqual(abs(uv),vec2(3.402823e38))) && all(lessThanEqual(abs(dx),vec2(3.402823e38))) && all(lessThanEqual(abs(dy),vec2(3.402823e38))) && footprint > 1.5625 && footprint <= 3.402823e38)) return center;
    vec2 lo = rect.xy + .5 / size;
    vec2 hi = lo + max(rect.zw - 1.0 / size, vec2(0));
    vec4 sum = vec4(0);
    for (int i=0; i<4; i++) {
        float sx = (i & 2) != 0 ? 1.0 : -1.0, sy = (i & 1) != 0 ? 1.0 : -1.0;
        vec4 tap = floor(textureLod(atlas, vec3(clamp(uv + .25 * (sx * dx + sy * dy), lo, hi), float(page)), 0.0) * 255.0 + .5);
        sum += vec4(tap.rgb * tap.a, tap.a);
    }
    if (sum.a == 0.0) return center;
    return vec4(floor(sum.rgb / sum.a + .5) / 255.0, center.a);
}
struct Layer { vec2 uv; uint page; vec4 rect; vec2 dx; vec2 dy; };
vec4 directory(uint entry) {
    return floor(texelFetch(atlas, ivec3(int(entry % 2048u), int(entry / 2048u), 0), 0) * 255.0 + .5);
}
vec4 sheet(uint material) {
    vec4 a = directory(1u + 2u * material), b = directory(2u + 2u * material);
    return vec4(a.x + a.y * 256.0, a.z + a.w * 256.0, b.x + b.y * 256.0, b.z + b.w * 256.0);
}
// Euclidean remainder over the whole signed range, in defined unsigned arithmetic.
uint wrap(int value, uint period) {
    if (value >= 0) return uint(value) % period;
    return ((uint(value) ^ 2147483648u) % period + period - 2147483648u % period) % period;
}
Layer tiledLayer(vec4 header, ivec2 tile, vec2 local, vec2 gx, vec2 gy) {
    uint columns = uint(header.z), rows = uint(header.w);
    vec2 at_local=local,at_gx=gx,at_gy=gy;
    uint index;
    if ((columns & 32768u) != 0u) {
        uvec2 grid=uvec2(columns & 31u,rows & 31u);
        uvec2 period=uvec2((columns >> 5u) & 511u,(rows >> 5u) & 511u);
        vec2 scale=vec2(grid)/vec2(period);
        vec2 inside=vec2(local.x+local.y-0.5,local.y-local.x+0.5);
        vec2 p=(vec2(wrap(tile.x,period.x),wrap(tile.y,period.y))+inside)*scale;
        uvec2 cell=uvec2(floor(p)) % grid;
        index=cell.y*grid.x+cell.x;at_local=fract(p);
        at_gx=vec2(gx.x+gx.y,gx.y-gx.x)*scale;at_gy=vec2(gy.x+gy.y,gy.y-gy.x)*scale;
    } else if (columns > 0u && rows > 0u) {
        index = wrap(tile.x, columns) * rows + (rows - wrap(tile.y, rows)) % rows;
    } else {
        uint hash = uint(tile.x) * 7u + uint(tile.y) * 13u;
        index = (hash > 2147483648u ? ~hash + 1u : hash) % uint(max(header.y, 1.0));
    }
    uint entry = uint(header.x) + 2u * index;
    vec4 a = directory(entry), b = directory(entry + 1u);
    uint high = uint(b.z);
    vec2 size = vec2(textureSize(atlas, 0).xy);
    vec4 rect = vec4(a.x + a.y * 256.0, a.z + a.w * 256.0, b.x + float(high & 15u) * 256.0, b.y + float(high >> 4u) * 256.0) / size.xyxy;
    vec2 span = max(rect.zw - 1.0 / size, vec2(0));
    return Layer(rect.xy + .5 / size + at_local * span, uint(b.w), rect, at_gx * span, at_gy * span);
}
// Mixed ground, as sprites.wgsl: procedural layer kernel and world-anchored noise.
vec3 ground(vec3 rgb, uint kind) {
    vec3 base = vec3(.18);
    float amount = .55;
    if (kind == 6u) { base = vec3(.82,.835,.85); amount = .14; }
    else if (kind == 8u) { base = vec3(.42,.57,.65); amount = .20; }
    else if (kind == 9u) { base = vec3(.10,.08,.05); amount = .35; }
    else if (kind == 10u) { base = vec3(.22,.36,.33); amount = .25; }
    else if (kind != 5u && kind != 7u && kind != 12u) return rgb;
    return base + dot(rgb, vec3(1.0 / 3.0)) * amount;
}
vec4 mixed(vec4 texel, uint material, uint appearance, uint tint) {
    uint scene = material;
    if ((appearance & 2147483648u) != 0u && scene == 8u) return texel;
    uint kind = 0u;
    switch (material) {
        case 8u: kind = 8u; break;
        case 9u: kind = 9u; break;
    }
    vec4 color = vec4(ground(texel.rgb, kind), texel.a);
    if (scene == 4u || scene == 7u) {
        float shade = tint == 1u ? .92 : tint == 2u ? .78 : tint == 3u ? .72 : 1.0;
        color.rgb /= shade;
    }
    return color;
}
float lattice(ivec2 p) {
    uint hash = (uint(p.x) * 2654435761u) ^ (uint(p.y) * 2246822519u);
    hash = (hash ^ (hash >> 15u)) * 739982445u;
    return float((hash ^ (hash >> 12u)) & 255u) / 255.0;
}
float value(ivec2 tile, vec2 inside, int cells) {
    vec2 scaled = inside * float(cells), cell = floor(scaled), t = scaled - cell;
    vec2 u = t * t * (3.0 - 2.0 * t);
    ivec2 at = tile * cells + ivec2(cell);
    float a = lattice(at), b = lattice(at + ivec2(1,0));
    float c = lattice(at + ivec2(0,1)), d = lattice(at + ivec2(1,1));
    float top = a + (b - a) * u.x, bottom = c + (d - c) * u.x;
    return top + (bottom - top) * u.y;
}
float edge(float share, float noise) {
    if (share <= 0.0) return 0.0;
    if (share >= 1.0) return 1.0;
    return clamp((share - .5) * 4.0 + .5 + (noise - .5) * 2.6, 0.0, 1.0);
}
float margin(ivec2 tile, vec2 inside) {
    vec2 q = (vec2(tile & ivec2(31)) + inside) / 32.;
    vec3 phase = q.x * vec3(11., 43., -91.) + q.y * vec3(-17., 29., 137.);
    return dot(abs(fract(phase) - .5), vec3(1., .6, .4)) - .5;
}
float soil(uint word, vec2 p, float ripple) {
    float side = float((word >> 8u) & 63u);
    bvec4 edges = notEqual(uvec4(word) & uvec4(16, 32, 64, 128), uvec4(0));
    vec4 d = mix(vec4(1), vec4(p.x, side-p.x, p.y, side-p.y), edges);
    return 1. - smoothstep(0., .18 + .30 * ripple, min(min(d.x, d.y), min(d.z, d.w)));
}
float shoreEdge(float share, float water, float noise) {
    if (share <= water) return edge(share, .5);
    float cover = edge(water, .5);
    return cover + (1.0 - cover) * edge((share - water) / (1.0 - water), noise);
}
float junctionShare(uint word, uint material) {
    uint present = 0u, matching = 0u;
    for (uint slot = 0u; slot < 4u; slot++) {
        uint cell = (word >> (slot * 5u)) & 31u;
        present += cell != 31u ? 1u : 0u;
        matching += cell == material ? 1u : 0u;
    }
    return float((matching * 255u + present / 2u) / max(present, 1u)) / 255.0;
}
float junctionWater(uint word) {
    return junctionShare(word, 10u) + junctionShare(word, 12u);
}
vec4 shaded(vec4 texel, vec4 color, uint tint, uint appearance) {
    if (texel.a <= 0.0) discard;
    if (coverageOnly) return texel;
    if (tint == 4u) {
        return vec4(mix(texel.rgb, vec3(.14901961,.44313726,.74509805), .14), texel.a);
    }
    bool ramp = tint >= 21u && tint <= 26u;
    uint kind = ramp ? tint - 16u : tint;
    if ((kind >= 5u && kind <= 10u) || kind == 12u) {
        float shade = (kind == 7u ? .72 : kind == 12u ? .78 : 1.0) * (ramp ? (kind == 6u ? .98 : .92) : 1.0);
        return vec4(ground(texel.rgb, kind) * shade, texel.a);
    }
    if ((appearance & 1u) != 0u && tint <= 3u) {
        uint palette = (appearance >> 1u) & 7u;
        vec3 scales = vec3(1000);
        if (palette == 0u) scales = vec3(990,1000,970);
        if (palette == 1u) scales = vec3(950,1000,980);
        if (palette == 2u) scales = vec3(940,1000,930);
        if (palette == 3u) scales = vec3(1040,980,880);
        if (palette == 4u) scales = vec3(1030,1000,900);
        float canopy = float(min((appearance >> 14u) & 1023u, 1000u)) / 1000.0;
        vec3 factor = color.rgb * (scales / 1000.0) * (1.0 - .12 * canopy);
        return vec4(floor(clamp(texel.rgb * 255.0 * factor, vec3(0), vec3(255)) + .5) / 255.0, texel.a);
    }
    return texel * color;
}
vec4 sampleLayer(Layer layer, bool filtered) {
    return terrainSample(layer.uv, layer.page, layer.rect,
        filtered ? layer.dx : vec2(0), filtered ? layer.dy : vec2(0));
}
vec3 coastBasis(float t) {
    return vec3(.5 * (1.-t) * (1.-t), .5 + t * (1.-t), .5 * t * t);
}
vec2 coastRow(uint word, vec3 w) {
    uvec3 cells = uvec3(word, word >> 8u, word >> 16u);
    return vec2(dot(w, vec3(cells & 15u)), dot(w, vec3((cells >> 4u) & 15u)));
}
float coastMask(uint bits, vec3 u, vec3 v) {
    uvec3 rows = uvec3(bits, bits >> 3u, bits >> 6u);
    vec3 shares = u.x*vec3(rows & 1u) + u.y*vec3((rows >> 1u) & 1u) + u.z*vec3((rows >> 2u) & 1u);
    return dot(v, shares);
}
vec4 coast(ivec2 tile, vec2 inside, vec2 local, vec2 gx, vec2 gy, vec4 ground) {
    bool overlay = vBank.w > 0.;
    vec4 rows = overlay ? vBank : vRect3;
    vec3 u = coastBasis(vUv.x), v = coastBasis(vUv.y);
    vec2 field = (v.x * coastRow(uint(rows.x), u) + v.y * coastRow(uint(rows.y), u)
        + v.z * coastRow(uint(rows.z), u)) / 15.;
    if (overlay && field.x <= .08) return ground;
    vec2 p = (vec2(tile & ivec2(63)) + inside) * .09817477;
    vec3 swell = sin(p.x * vec3(5.,-3.,13.) + p.y * vec3(2.,7.,-5.));
    float reach = smoothstep(0., .3, min(field.x,1.-field.x));
    float level = field.x + reach * dot(swell, vec3(.071,.047,.021));
    float wet = smoothstep(.16 + .07*swell.y, .46, level);
    float sea = smoothstep(.42, .69 + .08*swell.x, level);
    float depth = field.y * smoothstep(.62, .96, level);
    float middle = smoothstep(.01,.5333333,depth);
    float deep = smoothstep(.5333333,.99,depth);
    uint masks = uint(rows.w) | ((vPages.z >> 16u) << 24u);
    if (overlay) {
        uint bits = uint(rows.w) - 1u;
        masks = (bits & 511u) | ((bits >> 9u) << 18u);
    }
    // Keep the expensive atlas filter at one site, as in WGSL.
    float sand = 1., pale = 0.;
    if (sea < 1.) {
        if ((masks >> 18u) != 0u) pale = smoothstep(.15,.85,coastMask(masks >> 18u,u,v));
        uint dry = vPages.z & 255u;
        if (overlay) {
            sand = smoothstep(.14,.24,field.x);
        } else if (dry != 2u) {
            float ripple = margin(tile,inside);
            float apron = dry == 17u || dry == 19u ? soil(masks >> 9u,vUv,ripple)
                : 1. - smoothstep(.20,.80,coastMask(masks >> 9u,u,v)+.19*ripple);
            sand = max(smoothstep(.12,.32,field.x),apron);
        }
    }
    vec4 land = mix(vec4(1),vec4(.76,.80,.86,1),wet) * (1.-sea);
    float shallow = sea * (1.-middle);
    float ford = shallow * coastMask(masks & 511u,u,v);
    float clearWater = shallow - ford;
    float wash = 1. - smoothstep(.56,.94,level);
    vec4 colour = vec4(.085,.13,.065,0.) * (wash * clearWater);
    if (overlay) colour += ground * land * (1.-sand);
    uint first = sea == 1. && ford == 0. ? 3u : 0u;
    uint limit = middle > 0. ? (deep > 0. ? 7u : 6u) : (sea > 0. ? 5u : 3u);
    for (uint i = first; i < limit; i++) {
        uint material = 2u;
        vec4 weight;
        switch (i) {
            case 0u: weight = land * (sand * (1.-pale)) + vec4(.15*ford); break;
            case 1u: material = 3u; weight = land * (sand*pale); break;
            case 2u: weight = overlay ? vec4(0) : land * (1.-sand); break;
            case 3u: material = 10u; weight = vec4(clearWater); break;
            case 4u: material = 12u; weight = vec4(.85*ford); break;
            case 5u: material = 5u; weight = vec4(sea*(middle-deep)); break;
            default: material = 11u; weight = vec4(sea*deep); break;
        }
        if (weight.a <= 0.) continue;
        vec4 header = i == 2u ? vRect : sheet(material);
        colour += sampleLayer(tiledLayer(header,tile,local,gx,gy),true) * weight;
    }
    if (abs(level - .5) < .05) {
        float grit = margin(tile,inside);
        float crest = 1. - smoothstep(.003,.019,abs(level-.50+.013*grit));
        float foam = crest * clamp(.23 + 1.90*grit + .22*swell.z,0.,.85);
        colour.rgb = mix(colour.rgb,vec3(.99,.98,.89),foam);
    }
    return colour;
}
vec2 roadCover(uint bits, vec2 p, ivec2 tile) {
    vec2 a = abs(p);
    uint sx = p.x < 0. ? 1u : 0u, sy = p.y < 0. ? 1u : 0u;
    bool centre = (bits & 1u) != 0u;
    float d = centre ? length(p) : 1.;
    if ((bits & (2u << sx)) != 0u) d = min(d, a.y);
    if ((bits & (8u << sy)) != 0u) d = min(d, a.x);
    if (centre && (bits & (p.x + p.y < 0. ? 256u : 32u)) != 0u) d = min(d, .70710678 * abs(p.x - p.y));
    if (centre && (bits & (p.x - p.y < 0. ? 64u : 128u)) != 0u) d = min(d, .70710678 * abs(p.x + p.y));
    if (!centre && (bits & (32u << (sx + sy * 2u))) != 0u) d = .70710678 * (1. - a.x - a.y);
    vec2 q = (vec2(tile & ivec2(15)) + p + .5) / 16.;
    vec3 phase = q.x * vec3(59., -35., 29.) + q.y * vec3(21., 69., -51.);
    float verge = dot(abs(fract(phase) - .5), vec3(1., .6, .4));
    if ((bits & 31u) == 31u) d = min(d, length(p) - .14);
    float cover = 1. - smoothstep(.255, .35, d + .095 * verge * verge);
    return vec2(cover, (bits & 31u) == 31u ? 0. : .21 * (1. - smoothstep(.012, .062, abs(d - .14))));
}
vec4 terrainColour(vec4 texel, uint appearance, ivec2 tile, vec2 local, vec2 gx, vec2 gy) {
    // Keep a single coast sampling site after the ordinary, mixed and
    // water paths converge. Inline filtering is expensive to duplicate.
    bool coastOnly = (vSolid & 4u) != 0u && vPages.w == 29u;
    vec4 surface_texel = texel;
    if (!coastOnly) surface_texel = shaded(texel, vColor, vTint % 32u, appearance);
    if (coastOnly || vBank.w > 0.) {
        surface_texel = coast(tile,fract(vUv),local,gx,gy,surface_texel);
        if (coastOnly) surface_texel = shaded(surface_texel, vColor, vTint % 32u, appearance);
    }
    if (coverageOnly) return surface_texel;
    bool slope = vSolid == 3u && (vPages.w & 1u) != 0u && vRect3.w < 0.;
    if (slope || ((vSolid & 4u) != 0u && vPages.x >> 30u == 1u)) {
        uint bits = slope ? uint(-vRect3.w) : (vPages.x >> 19u) & 2047u;
        if (slope) { tile = ivec2(vRect3.xy); local = vUv3; }
        // A rounded shore can extend past its tile. Only texture coordinates wrap.
        vec2 p = slope ? vec2(local.x + local.y - 1., local.y - local.x) : vUv - .5;
        vec2 band = roadCover(bits, p, slope ? tile : tile - ivec2(floor(vUv)));
        uint material = bits >> 9u == 1u ? 2u : bits >> 9u == 2u ? 24u : 18u;
        if (band.x > 0.) {
            vec4 road = sampleLayer(tiledLayer(sheet(material), tile, local, gx, gy), true);
            surface_texel = mix(surface_texel, vec4(road.rgb * (1. - band.y), road.a), band.x);
        }
    }
    float lit = 1.0 + vShade * .04;
    return vec4(surface_texel.rgb * lit * vFog, surface_texel.a);
}
void main() {
    vec2 dx = dFdx(vUv), dy = dFdy(vUv);
    if (vSolid == 64u) {
        vec2 q = vUv / vRect.xy;
        float distance = abs(dot(q, q) - 1.0) / max(.0001, 2.0 * length(vUv / (vRect.xy * vRect.xy)));
        if (distance > vRect.z * .5) discard;
        result = vColor; return;
    }
    if (vSolid == 0u) {
        if ((vPages.w & 128u) != 0u && dot(abs((vUv - vRect.xy) / vRect.zw - .5), vec2(1)) > .5) discard;
        // Quad pages.w bit 0 marks nearest-sampled terrain, not an object.
        vec4 texel = (vPages.w & 1u) == 0u ? boxAverage(vUv, vPages.x, vRect, dx, dy) : vec4(-1.0);
        if (texel.a < 0.0) texel = ownerSample(vUv, vPages.x);
        if (texel.a <= 0.0) discard;
        if (vColor.r > 1.0) texel.r = min(texel.r, 1.0 / vColor.r);
        result = texel * vColor;
        return;
    }
    if (vSolid == 2u) { result = vec4(vColor.rgb * (1.0 + vShade * .04) * vFog, vColor.a); return; }
    vec2 dx2 = dFdx(vUv2), dy2 = dFdy(vUv2);
    vec2 dx3 = dFdx(vUv3), dy3 = dFdy(vUv3);
    bool blend = (vSolid & 3u) == 3u;
    bool landscape = (vPages.w & 1u) != 0u, mixing = vSolid >= 8u, junction = vSolid >= 24u;
    bool tiled = (vSolid & 4u) != 0u;
    vec2 inside = vec2(0), local = vec2(0), gx = vec2(0), gy = vec2(0);
    ivec2 tile = ivec2(0);
    if (tiled) {
        if (!junction && vRect.y < 1.0) discard;
        vec2 cell = floor(vUv);
        inside = vUv - cell;
        int x = int(vPages.x);
        tile = ivec2(vPages.x >> 30u == 1u ? (x << 13) >> 13 : x, int(vPages.y)) + ivec2(cell);
        local = vec2(.5 + .5 * (inside.x - inside.y), .5 * (inside.x + inside.y));
        gx = vec2(.5 * (dx.x - dx.y), .5 * (dx.x + dx.y));
        gy = vec2(.5 * (dy.x - dy.y), .5 * (dy.x + dy.y));
    }
    uint appearance = vPages.w;
    bool coastOnly = tiled && appearance == 29u;
    vec4 texel = vec4(0);
    if (!coastOnly && !blend && !mixing) {
        Layer layer = Layer(vUv, vPages.x, vRect, dx, dy);
        if (tiled) layer = tiledLayer(vRect, tile, local, gx, gy);
        texel = sampleLayer(layer, landscape);
    } else if (!coastOnly) {
        vec3 shares = vWeights;
        uint palette = appearance & 15u;
        float ripple = 0.;
        if (tiled && landscape && blend) {
            float bed = mixing ? shares.z : shares.y;
            bool forest = palette < 11u && (appearance & 536870912u) != 0u &&
                ((appearance >> 4u) & 1023u) == ((appearance >> 14u) & 1023u);
            if (palette == 15u || (forest && bed > 0. && bed < 1.)) ripple = margin(tile, inside);
            if (forest) {
                float litter = bed + 1.8 * ripple * bed * (1. - bed);
                appearance = (appearance & ~(1023u << 14u)) | (uint(round(litter * 1000.)) << 14u);
                if (mixing) shares.z = litter;
                else shares = vec3(1. - litter, litter, 0.);
            } else if (palette == 15u) {
                float cover = soil(appearance, vUv, ripple);
                shares = vec3(1. - cover, cover, 0.);
            }
        }
        bool single = !blend || (landscape && !mixing && (shares.y <= 0.0 || shares.y >= 1.0));
        bool bedOnly = blend && single && shares.y >= 1.0;
        vec3 weights = vec3(1,0,0);
        uint count = 1u;
        if (blend && !single) { weights = shares; count = landscape && !mixing ? 2u : 3u; }
        if (landscape && blend && ((vPages.w >> 1u) & 7u) == 6u) {
            float water = clamp((vWeights.y - .5) * 4.0 + .5, 0.0, 1.0);
            weights = vec3(1.0 - water, water, 0.0);
        }
        float noise = .5;
        if (mixing && !junction) {
            float middle = shares.x + shares.y;
            if ((vSolid >= 16u || shares.z < 1.0) &&
                ((shares.x > 0.0 && shares.x < 1.0) ||
                 (vSolid >= 16u && middle > 0.0 && middle < 1.0))) {
                noise = .6 * value(tile, inside, 1) + .4 * value(tile, inside, 4);
            }
            uint top = (vPages.z >> 16u) & 255u, midMaterial = (vPages.z >> 8u) & 255u;
            float water = top == 10u || top == 12u ? shares.x + (midMaterial == 10u || midMaterial == 12u ? shares.y : 0.0) : 0.0;
            float over = shoreEdge(shares.x, water, noise);
            weights = vec3((1.0 - shares.z) * (1.0 - over), shares.z, (1.0 - shares.z) * over);
            if (vSolid >= 16u) { float mid = shoreEdge(middle, water, noise); weights = vec3(1.0 - mid, mid - over, over); }
        }
        uint groundCount = 0u;
        if (junction) {
            groundCount = min(uint(vRect.z), 12u);
            count = groundCount + 1u;
            noise = .6 * value(tile, inside, 1) + .4 * value(tile, inside, 4);
        }
        vec3 bary = vec3(shares.xy, 1.0 - shares.x - shares.y);
        float water = junction ? dot(vec3(junctionWater(uint(vRect3.x)), junctionWater(uint(vRect3.y)), junctionWater(uint(vRect3.z))), bary) : 0.0;
        float cumulative = 0.0, previous = 0.0;
        // One filtered sampling site, with the same varying bound as WGSL.
        for (uint index = 0u; index < count; index++) {
            Layer layer = Layer(vUv, vPages.x, vRect, dx, dy);
            vec4 header = vRect;
            uint material = 0u;
            float weight = 1.0;
            if (single) {
                if (bedOnly) { layer = Layer(vUv2, vPages.y, vRect2, dx2, dy2); header = vRect2; }
            } else if (junction) {
                if (index < groundCount) {
                    // Four 5-bit codes per word: rect x, y and, above, rect w.
                    uint slot = groundCount - 1u - index;
                    vec3 words = vec3(vRect.x, vRect.y, vRect.w);
                    uint word = uint(words[slot / 4u]);
                    material = (word >> ((slot % 4u) * 5u)) & 31u;
                    if (material == 31u) continue;
                    vec3 observations = vec3(junctionShare(uint(vRect3.x), material), junctionShare(uint(vRect3.y), material), junctionShare(uint(vRect3.z), material));
                    cumulative += dot(observations, bary);
                    float threshold = shoreEdge(cumulative, water, noise);
                    weight = (threshold - previous) * (1.0 - shares.z);
                    previous = threshold;
                    if (weight <= 0.0) continue;
                    header = sheet(material);
                } else { weight = shares.z; header = vRect2; material = (vPages.z >> 8u) & 255u; }
            } else {
                weight = weights[index];
                if (index == 1u) { layer = Layer(vUv2, vPages.y, vRect2, dx2, dy2); header = vRect2; }
                if (index == 2u) { layer = Layer(vUv3, vPages.z, vRect3, dx3, dy3); header = vRect3; }
                material = (vPages.z >> (index * 8u)) & 255u;
            }
            if (weight <= 0.0) continue;
            if (tiled) layer = tiledLayer(header, tile, local, gx, gy);
            vec4 sampled = sampleLayer(layer, landscape && palette != 15u);
            if (mixing && !coverageOnly) sampled = mixed(sampled, material, vPages.w, vTint % 32u);
            if (single) texel = sampled; else texel += sampled * weight;
        }
    }
    result = terrainColour(texel, appearance, tile, local, gx, gy);
}`;
export function terrainShaders(vertex) {
    return [vertex, FRAGMENT];
}
