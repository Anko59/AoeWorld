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

function drawWorld(gl, count, worldCount) {
    if (worldCount) gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, worldCount);
    if (worldCount < count) {
        // Screen-ordered actors read only the world contact depth.
        gl.depthMask(false);
        if (worldCount) instanceOffset(gl, worldCount * STRIDE);
        gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, count - worldCount);
        if (worldCount) instanceOffset(gl, 0);
        gl.depthMask(true);
    }
}

const draws = { stride: STRIDE, instanceLayout, drawWorld };

export function instanceDraws() {
    return draws;
}
