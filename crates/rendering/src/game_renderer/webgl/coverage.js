// Coverage effects specialize the shared sprite shaders. Final depth and
// visible alpha determine where the contour pass paints.
export function coverageShaders([vertex, fragment]) {
    // Hidden units and hovered bodies draw the same packets with two programs.
    const only = wanted => vertex.replace('void main()', 'void spriteVertex()') + `
void main() {
    if (color.w < 0.0 || !(${wanted})) { gl_Position = vec4(2,2,2,1); return; }
    spriteVertex();
}`;
    // Only alpha/discard/depth determine mask bits. Leave RGB unwritten so
    // the shader compiler eliminates terrain colour, tint and owner-ramp work.
    const mask = fragment.replace('out vec4 result;',
        'vec4 result;\nlayout(location=1) out highp uint coverage;')
        .replace('const bool coverageOnly = false;', 'const bool coverageOnly = true;')
        .replace('void main()', 'void worldColour()') + `
void main() {
    // A solid face always writes depth. Textured faces must still run their
    // alpha discard before they can replace coverage from farther objects.
    if (vSolid == 2u) { coverage = 0u; return; }
    worldColour();
    bool body = vSolid == 0u && result.a >= .8;
    coverage = (body && (vPages.w & 4u) != 0u ? 1u : 0u)
             | (body && (vPages.w & 48u) != 0u ? 2u : 0u);
}`;
    return [[vertex, fragment], [vertex, mask],
        [only('(pages.w & 8u) != 0u && (pages.w & 48u) == 0u'), SILHOUETTE],
        [only('(pages.w & 48u) != 0u'), CONTOUR], [SCREEN, SHADOWS], [SCREEN, OUTLINE]];
}

const SCREEN = `#version 300 es
void main() {
    vec2 corner = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
    gl_Position = vec4(corner * 2.0 - 1.0, 0, 1);
}`;

// The strongest shadow over each pixel was gathered; lay it once.
const SHADOWS = `#version 300 es
precision highp float;
uniform highp sampler2D mask;
uniform vec2 pixel;
out vec4 result;
void main() {
    // The darkest core keeps a little over 40 % of the light.
    float alpha = min(texture(mask, gl_FragCoord.xy * pixel).a, 0.58);
    if (alpha <= 0.0) discard;
    result = vec4(0, 0, 0, alpha);
}`;

// Every hidden body goes into one layer, so that a crowd gets one outline
// around it and one faint fill, however many stand behind the wood.
const SILHOUETTE = `#version 300 es
precision highp float;
precision highp int;
uniform highp sampler2DArray atlas;
in vec2 vUv;
flat in uvec4 vPages;
flat in vec4 vRect;
flat in vec4 vRect2;
out vec4 result;
void main() {
    vec2 lo = min(vRect.xy, vRect.xy + vRect.zw);
    vec2 hi = max(vRect.xy, vRect.xy + vRect.zw);
    if (any(lessThan(vUv, lo)) || any(greaterThanEqual(vUv, hi))) discard;
    if (textureLod(atlas, vec3(vUv, float(vPages.x)), 0.0).a < .8) discard;
    result = vec4(vRect2.rgb, 1);
}`;

const OUTLINE = `#version 300 es
precision highp float;
precision highp int;
uniform highp sampler2D silhouette;
uniform highp usampler2D mask;
uniform vec2 maskScale;
out vec4 result;
float alphaAt(ivec2 texel) {
    return texelFetch(silhouette, clamp(texel, ivec2(0), textureSize(silhouette, 0) - 1), 0).a;
}
void main() {
    ivec2 texel = ivec2(gl_FragCoord.xy * maskScale);
    vec4 centre = texelFetch(silhouette, texel, 0);
    if (centre.a < .5 || (texelFetch(mask, texel, 0).r & 1u) == 0u) discard;
    float around = min(min(alphaAt(texel - ivec2(1, 0)), alphaAt(texel + ivec2(1, 0))),
        min(alphaAt(texel - ivec2(0, 1)), alphaAt(texel + ivec2(0, 1))));
    result = vec4(centre.rgb, around < .5 ? 1.0 : .22);
}`;

const CONTOUR = `#version 300 es
precision highp float;
precision highp int;
uniform highp sampler2DArray atlas;
uniform highp usampler2D mask;
uniform vec2 maskScale;
in vec2 vUv;
flat in uvec4 vPages;
flat in vec4 vRect;
out vec4 result;
float alphaAt(vec2 uv) {
    vec2 lo = min(vRect.xy, vRect.xy + vRect.zw);
    vec2 hi = max(vRect.xy, vRect.xy + vRect.zw);
    if (any(lessThan(uv, lo)) || any(greaterThanEqual(uv, hi))) return 0.0;
    return textureLod(atlas, vec3(uv, float(vPages.x)), 0.0).a;
}
float edge(vec2 dx, vec2 dy, float width) {
    float x = min(alphaAt(vUv - dx * width), alphaAt(vUv + dx * width));
    float y = min(alphaAt(vUv - dy * width), alphaAt(vUv + dy * width));
    return 1.0 - min(x, y);
}
void main() {
    vec2 dx = dFdx(vUv), dy = dFdy(vUv);
    uint coverage = texelFetch(mask, ivec2(gl_FragCoord.xy * maskScale), 0).r;
    if (alphaAt(vUv) < .8 || (coverage & 2u) == 0u) discard;
    float opacity = edge(dx, dy, 1.25) * .65;
    if ((vPages.w & 32u) != 0u)
        opacity = edge(dx, dy, 1.25) * .4 + edge(dx, dy, 3.0) * .22 + edge(dx, dy, 5.0) * .12;
    if (opacity <= .01) discard;
    result = vec4(1,.88,.55,opacity);
}`;
