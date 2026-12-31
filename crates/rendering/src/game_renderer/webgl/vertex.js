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
flat out vec4 vBank;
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
    vBank = vec4(0);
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
                if (terrainBlend0.x < -16.) {
                    uvec2 axes = uvec2(-1.-terrainBlend0.x, terrainBlend0.y);
                    vUv = (vec2((axes >> (8u*corner)) & 255u) - 64.) / 128.;
                    vBank = uv;
                }
                vRect = sheet(pages.z & 255u);
                vSolid = 5u;
            }
            if (color.w == -3.0) {
                if (tiled) {
                    vRect2 = sheet((pages.z >> 8u) & 255u);
                    if (pages.w != 29u && (uint(terrainBlend0.z) & 3u) != 3u) vRect3 = sheet((pages.z >> 16u) & 255u);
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
export function terrainVertex() {
    return VERTEX;
}
