const STRIDE = 112;
const FULL_SIZE_PIXELS = 1048576;

function instanceLayout(gl, buffer) {
    const vao = gl.createVertexArray();
    if (!vao) throw new Error('WebGL2 instance layout allocation failed');
    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    for (let slot = 0; slot < 7; slot++) {
        gl.enableVertexAttribArray(slot);
        gl.vertexAttribDivisor(slot, 1);
    }
    instanceOffset(gl, 0);
    return vao;
}

function instanceOffset(gl, offset) {
    for (let slot = 0; slot < 6; slot++)
        gl.vertexAttribPointer(slot, 4, gl.FLOAT, false, STRIDE, offset + slot * 16);
    gl.vertexAttribIPointer(6, 4, gl.UNSIGNED_INT, STRIDE, offset + 96);
}

function drawRange(gl, start, end) {
    if (start === end) return;
    if (start) instanceOffset(gl, start * STRIDE);
    gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, end - start);
}

// Ground art lies on the terrain without testing depth.
function drawGround(gl, start, end) {
    if (start === end) return;
    gl.depthMask(false);
    gl.depthFunc(gl.ALWAYS);
    drawRange(gl, start, end);
    gl.depthFunc(gl.LEQUAL);
    gl.depthMask(true);
}

// `lay` draws the gathered shadow layer where the shadows [shadowStart, shadowEnd) were.
function drawWorld(gl, count, worldCount, groundStart, groundEnd, coverage = false,
    shadowStart = groundStart, shadowEnd = shadowStart, lay = null) {
    drawRange(gl, 0, groundStart);
    if (!coverage) {
        drawGround(gl, groundStart, shadowStart);
        if (shadowEnd > shadowStart) lay();
        drawGround(gl, shadowEnd, groundEnd);
    }
    drawRange(gl, groundEnd, worldCount);
    if (worldCount < count) {
        // Screen-ordered actors read only the world contact depth.
        gl.depthMask(false);
        drawRange(gl, worldCount, count);
        gl.depthMask(true);
    }
    if ((worldCount > 0 && worldCount < count) ||
        (groundEnd > 0 && groundEnd < worldCount) ||
        (!coverage && (shadowStart > 0 || shadowEnd > 0)))
        instanceOffset(gl, 0);
}

// Screen layers that must not add up where sprites overlap: cast shadows keep
// the strongest value per pixel and hidden units form one silhouette.
// Programs: 0 world, 2 silhouette, 3 hover rim, 4 shadow layer, 5 outline.
function layer(bridge, name, width, height, filter) {
    const found = bridge.layers[name];
    if (found && found.width === width && found.height === height) return found;
    releaseLayer(bridge, name);
    const gl = bridge.gl, texture = gl.createTexture(), frame = gl.createFramebuffer();
    if (!texture || !frame) throw new Error('WebGL2 screen layer allocation failed');
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA8, width, height);
    gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, texture, 0);
    if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE)
        throw new Error('WebGL2 screen layer incomplete');
    gl.bindTexture(gl.TEXTURE_2D, null);
    gl.activeTexture(gl.TEXTURE0);
    return bridge.layers[name] = { texture, frame, width, height };
}

function releaseLayer(bridge, name) {
    const found = bridge.layers[name];
    if (!found) return;
    bridge.gl.deleteFramebuffer(found.frame);
    bridge.gl.deleteTexture(found.texture);
    delete bridge.layers[name];
}

function layerBytes(bridge) {
    return Object.values(bridge.layers).reduce((sum, l) => sum + l.width * l.height * 4, 0);
}

function beginLayer(bridge, target) {
    const gl = bridge.gl;
    gl.bindFramebuffer(gl.FRAMEBUFFER, target.frame);
    gl.viewport(0, 0, target.width, target.height);
    gl.clearBufferfv(gl.COLOR, 0, [0, 0, 0, 0]);
    gl.disable(gl.DEPTH_TEST);
}

function endLayer(bridge) {
    const gl = bridge.gl;
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, gl.drawingBufferWidth, gl.drawingBufferHeight);
}

// Called with the atlas bound and the world instances uploaded.
function gatherShadows(bridge, start, end) {
    const gl = bridge.gl, { width, height } = bridge.canvas;
    const scale = width * height > FULL_SIZE_PIXELS ? 2 : 1;
    const target = layer(bridge, 'shadows', Math.ceil(width / scale), Math.ceil(height / scale), gl.LINEAR);
    beginLayer(bridge, target);
    gl.blendEquation(gl.MAX);
    gl.useProgram(bridge.programs[0]);
    drawRange(gl, start, end);
    instanceOffset(gl, 0);
    gl.blendEquation(gl.FUNC_ADD);
    gl.enable(gl.DEPTH_TEST);
    endLayer(bridge);
}

function layShadows(bridge) {
    const gl = bridge.gl, program = bridge.programs[4];
    gl.useProgram(program);
    gl.uniform2f(gl.getUniformLocation(program, 'pixel'),
        1 / gl.drawingBufferWidth, 1 / gl.drawingBufferHeight);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, bridge.layers.shadows.texture);
    gl.disable(gl.DEPTH_TEST);
    gl.bindVertexArray(bridge.screenVao);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.bindVertexArray(bridge.vao);
    gl.bindTexture(gl.TEXTURE_2D, null);
    gl.activeTexture(gl.TEXTURE0);
    gl.enable(gl.DEPTH_TEST);
    gl.useProgram(bridge.programs[0]);
}

// Called after the coverage pass with the contour instances bound and uploaded.
function outlineHidden(bridge, count, hover) {
    const gl = bridge.gl;
    const target = layer(bridge, 'silhouettes', ...bridge.coverageSize, gl.NEAREST);
    beginLayer(bridge, target);
    gl.disable(gl.BLEND);
    gl.useProgram(bridge.programs[2]);
    // Each hidden unit asks the coverage mask how much of it is covered.
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, bridge.mask);
    gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, count);
    gl.bindTexture(gl.TEXTURE_2D, null);
    gl.activeTexture(gl.TEXTURE0);
    gl.enable(gl.BLEND);
    endLayer(bridge);
    const scale = [bridge.coverageSize[0] / bridge.canvas.width,
        bridge.coverageSize[1] / bridge.canvas.height];
    const outline = bridge.programs[5];
    gl.useProgram(outline);
    gl.uniform2f(gl.getUniformLocation(outline, 'maskScale'), ...scale);
    gl.uniform1i(gl.getUniformLocation(outline, 'silhouette'), 2);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, bridge.mask);
    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D, target.texture);
    gl.bindVertexArray(bridge.screenVao);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.bindTexture(gl.TEXTURE_2D, null);
    gl.activeTexture(gl.TEXTURE1);
    if (hover) {
        const rim = bridge.programs[3];
        gl.enable(gl.DEPTH_TEST);
        gl.depthFunc(gl.GEQUAL);
        gl.depthMask(false);
        gl.useProgram(rim);
        gl.uniform2f(gl.getUniformLocation(rim, 'maskScale'), ...scale);
        gl.bindVertexArray(bridge.contourVao);
        gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, count);
    }
    gl.enable(gl.DEPTH_TEST);
    gl.bindTexture(gl.TEXTURE_2D, null);
    gl.activeTexture(gl.TEXTURE0);
}

const draws = {
    stride: STRIDE, instanceLayout, drawWorld, gatherShadows, layShadows, outlineHidden,
    releaseLayer, layerBytes,
};

export function instanceDraws() {
    return draws;
}
