// GLSL ES 3.00 counterpart of sprites.wgsl, six vertices per packet.
const VERTEX = `#version 300 es
precision highp float;
precision highp int;
layout(location=0) in vec4 positionRadius;
layout(location=1) in vec4 color;
layout(location=2) in vec4 uv;
layout(location=3) in vec4 depths;
layout(location=4) in vec4 terrainBlend0;
layout(location=5) in vec4 terrainBlend1;
layout(location=6) in uvec4 pages;
uniform highp sampler2DArray atlas;
out vec4 vColor;
out vec2 vUv;
out vec2 vUv2, vUv3;
out vec3 vWeights;
flat out uint vSolid;
flat out uint vTint;
flat out uvec4 vPages;
flat out vec4 vRect;
flat out vec4 vRect2;
flat out vec4 vRect3;
out float vShade;
out float vFog;
const vec2 corners[6] = vec2[6](
    vec2(-1,-1), vec2(1,-1), vec2(1,1),
    vec2(-1,-1), vec2(1,1), vec2(-1,1));
vec2 terrainUv(uint mode, uint corner) {
    const vec2 table[18] = vec2[18](
        vec2(.5,0), vec2(1,.5), vec2(.5,1), vec2(.5,0), vec2(.5,1), vec2(0,.5),
        vec2(.5,0), vec2(1,.5), vec2(0,.5), vec2(1,.5), vec2(.5,1), vec2(0,.5),
        vec2(.3,.3), vec2(.7,.3), vec2(.7,.7), vec2(.3,.3), vec2(.7,.7), vec2(.3,.7));
    return mode < 6u ? table[mode * 3u + corner] : vec2(0);
}
vec2 terrainAtlasUv(vec4 rect, vec2 local) {
    vec2 pixel = 1.0 / vec2(textureSize(atlas, 0).xy);
    return rect.xy + pixel * .5 + local * max(rect.zw - pixel, vec2(0));
}
// Terrain frame directory in rows 0-1 of page 0 (surface_mesh/directory.rs).
vec4 directory(uint entry) {
    return floor(texelFetch(atlas, ivec3(int(entry % 2048u), int(entry / 2048u), 0), 0) * 255.0 + .5);
}
vec4 sheet(uint material) {
    vec4 a = directory(1u + 2u * material), b = directory(2u + 2u * material);
    return vec4(a.x + a.y * 256.0, a.z + a.w * 256.0, b.x + b.y * 256.0, b.z + b.w * 256.0);
}
vec3 terrainTint(uint kind) {
    if (kind == 1u) return vec3(.92);
    if (kind == 2u) return vec3(.78);
    if (kind == 3u) return vec3(.72);
    return vec3(1);
}
void main() {
    uint vertex = uint(gl_VertexID);
    vPages = pages;
    vRect = uv;
    vRect2 = terrainBlend0;
    vRect3 = terrainBlend1;
    vUv2 = vec2(0);
    vUv3 = vec2(0);
    vWeights = vec3(1,0,0);
    vShade = 0.0;
    vFog = 1.0;
    if (color.w < 0.0) {
        // Skip the degenerate second triangle before any atlas fetch.
        if (vertex >= 3u) { gl_Position = vec4(2,2,2,1); return; }
        uint corner = vertex;
        if ((pages.z & 2147483648u) != 0u) {
            const float levels[4] = float[4](0.0, 0.45, 0.725, 1.0);
            vFog = levels[(pages.z >> (24u + corner * 2u)) & 3u];
        }
        vPages.z = pages.z & 16777215u;
        vec2 points[3] = vec2[3](positionRadius.xy, positionRadius.zw, color.xy);
        gl_Position = vec4(points[corner], 2.0 * depths[corner] - 1.0, 1);
        if (color.w == -2.0) {
            vColor = uv;
            vUv = vec2(0);
            vSolid = 2u;
            vTint = 0u;
            uint vertexCode = (uint(color.z) >> (12u + 4u * corner)) & 15u;
            vShade = float(vertexCode) - (vertexCode >= 8u ? 16.0 : 0.0);
        } else {
            uint code = uint(color.z);
            vec2 local = terrainUv(code % 8u, corner);
            bool tiled = code % 8u == 6u;
            vUv = terrainAtlasUv(uv, local);
            vColor = vec4(terrainTint((code / 8u) % 32u), 1);
            vSolid = 1u;
            vTint = code / 8u;
            uint vertexCode = (code >> (12u + 4u * corner)) & 15u;
            vShade = float(vertexCode) - (vertexCode >= 8u ? 16.0 : 0.0);
            if (tiled) {
                vec2 locals[3] = vec2[3](uv.xy, uv.zw, terrainBlend0.xy);
                vUv = locals[corner];
                vRect = sheet(pages.z & 255u);
                vSolid = 5u;
            }
            if (color.w == -3.0) {
                if (tiled) {
                    vRect2 = sheet((pages.z >> 8u) & 255u);
                    if ((uint(terrainBlend0.z) & 3u) != 3u) vRect3 = sheet((pages.z >> 16u) & 255u);
                } else {
                    vUv2 = terrainAtlasUv(terrainBlend0, local);
                    vUv3 = vRect3.w < 0. ? local : terrainAtlasUv(terrainBlend1, local);
                }
                vec3 weights[3] = vec3[3](vec3(1,0,0), vec3(0,1,0), vec3(0,0,1));
                vWeights = weights[corner];
                if ((pages.w & 1u) != 0u) {
                    float floorStrength = float(min((pages.w >> 4u) & 1023u, 1000u)) / 1000.0;
                    if ((pages.w & 536870912u) != 0u) {
                        floorStrength = float((uint(depths.w) >> (corner * 8u)) & 255u) / 255.0;
                    }
                    vWeights = vec3(1.0 - floorStrength, floorStrength, 0);
                    // Mode in the low two bits, the third palette word above.
                    uint modeWord = uint(terrainBlend0.z);
                    uint mode = modeWord & 3u;
                    if (tiled && mode != 0u) {
                        uint share = uint(terrainBlend1[corner]);
                        vWeights = vec3(float(share & 255u) / 255.0, float(share >> 8u) / 255.0, floorStrength);
                        if (mode == 3u) {
                            vRect = vec4(terrainBlend0.w, terrainBlend1.w, float((pages.z >> 16u) & 255u), float(modeWord >> 2u));
                            vWeights = vec3(weights[corner].xy, floorStrength);
                        }
                        vSolid |= 8u * mode;
                    }
                }
                vSolid |= 2u;
            }
        }
    } else {
        vec2 corner = corners[vertex];
        float quadDepth = pages.w == 2u && corner.y < 0.0 ? depths.y : depths.x;
        gl_Position = vec4(positionRadius.xy + corner * positionRadius.zw,
                           2.0 * quadDepth - 1.0, 1);
        vUv = uv.xy + vec2((corner.x + 1.0) * .5, (1.0 - corner.y) * .5) * uv.zw;
        vColor = color;
        vSolid = 0u;
        if (pages.w == 2u) { vSolid = 64u; vUv = corner * (uv.xy + vec2(1)); }
        vTint = 0u;
    }
}`;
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
vec4 terrainColour(vec4 texel, ivec2 tile, vec2 local, vec2 gx, vec2 gy) {
    vec4 worn = shaded(texel, vColor, vTint % 32u, vPages.w);
    if (coverageOnly) return worn;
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
            worn = mix(worn, vec4(road.rgb * (1. - band.y), road.a), band.x);
        }
    }
    float lit = 1.0 + vShade * .04;
    return vec4(worn.rgb * (vec3(1) - vec3(.20, .32, .38) * (float((vTint / 32u) % 16u) / 15.0)) * lit * vFog, worn.a);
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
    if (!blend && !mixing) {
        Layer layer = Layer(vUv, vPages.x, vRect, dx, dy);
        if (tiled) layer = tiledLayer(vRect, tile, local, gx, gy);
        result = terrainColour(sampleLayer(layer, landscape), tile, local, gx, gy);
        return;
    }
    bool single = !blend || (landscape && !mixing && (vWeights.y <= 0.0 || vWeights.y >= 1.0));
    bool bedOnly = blend && single && vWeights.y >= 1.0;
    vec3 weights = vec3(1,0,0);
    uint count = 1u;
    if (blend && !single) { weights = vWeights; count = landscape && !mixing ? 2u : 3u; }
    if (landscape && blend && ((vPages.w >> 1u) & 7u) == 6u) {
        float water = clamp((vWeights.y - .5) * 4.0 + .5, 0.0, 1.0);
        weights = vec3(1.0 - water, water, 0.0);
    }
    float noise = .5;
    if (mixing && !junction) {
        float middle = vWeights.x + vWeights.y;
        if ((vSolid >= 16u || vWeights.z < 1.0) &&
            ((vWeights.x > 0.0 && vWeights.x < 1.0) ||
             (vSolid >= 16u && middle > 0.0 && middle < 1.0))) {
            noise = .6 * value(tile, inside, 1) + .4 * value(tile, inside, 4);
        }
        uint top = (vPages.z >> 16u) & 255u, midMaterial = (vPages.z >> 8u) & 255u;
        float water = top == 10u || top == 12u ? vWeights.x + (midMaterial == 10u || midMaterial == 12u ? vWeights.y : 0.0) : 0.0;
        float over = shoreEdge(vWeights.x, water, noise);
        weights = vec3((1.0 - vWeights.z) * (1.0 - over), vWeights.z, (1.0 - vWeights.z) * over);
        if (vSolid >= 16u) { float mid = shoreEdge(middle, water, noise); weights = vec3(1.0 - mid, mid - over, over); }
    }
    uint groundCount = 0u;
    if (junction) {
        groundCount = min(uint(vRect.z), 12u);
        count = groundCount + 1u;
        noise = .6 * value(tile, inside, 1) + .4 * value(tile, inside, 4);
    }
    vec3 bary = vec3(vWeights.xy, 1.0 - vWeights.x - vWeights.y);
    float water = junction ? dot(vec3(junctionWater(uint(vRect3.x)), junctionWater(uint(vRect3.y)), junctionWater(uint(vRect3.z))), bary) : 0.0;
    float cumulative = 0.0, previous = 0.0;
    vec4 texel = vec4(0);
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
                vec3 shares = vec3(junctionShare(uint(vRect3.x), material), junctionShare(uint(vRect3.y), material), junctionShare(uint(vRect3.z), material));
                cumulative += dot(shares, bary);
                float threshold = shoreEdge(cumulative, water, noise);
                weight = (threshold - previous) * (1.0 - vWeights.z);
                previous = threshold;
                if (weight <= 0.0) continue;
                header = sheet(material);
            } else { weight = vWeights.z; header = vRect2; material = (vPages.z >> 8u) & 255u; }
        } else {
            weight = weights[index];
            if (index == 1u) { layer = Layer(vUv2, vPages.y, vRect2, dx2, dy2); header = vRect2; }
            if (index == 2u) { layer = Layer(vUv3, vPages.z, vRect3, dx3, dy3); header = vRect3; }
            material = (vPages.z >> (index * 8u)) & 255u;
        }
        if (weight <= 0.0) continue;
        if (tiled) layer = tiledLayer(header, tile, local, gx, gy);
        vec4 sampled = sampleLayer(layer, landscape);
        if (mixing && !coverageOnly) sampled = mixed(sampled, material, vPages.w, vTint % 32u);
        if (single) texel = sampled; else texel += sampled * weight;
    }
    result = terrainColour(texel, tile, local, gx, gy);
}`;
export function terrainShaders() {
    return [VERTEX, FRAGMENT];
}
