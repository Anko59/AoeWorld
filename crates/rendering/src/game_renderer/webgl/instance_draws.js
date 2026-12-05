const STRIDE = 112;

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

function drawWorld(gl, count, worldCount, groundStart, groundEnd, coverage = false) {
    drawRange(gl, 0, groundStart);
    if (groundStart < groundEnd && !coverage) {
        gl.depthMask(false);
        gl.depthFunc(gl.ALWAYS);
        drawRange(gl, groundStart, groundEnd);
        gl.depthFunc(gl.LEQUAL);
        gl.depthMask(true);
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
        (!coverage && groundStart > 0 && groundStart < groundEnd))
        instanceOffset(gl, 0);
}

const draws = { stride: STRIDE, instanceLayout, drawWorld };

export function instanceDraws() {
    return draws;
}
