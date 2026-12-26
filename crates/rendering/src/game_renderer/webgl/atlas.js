// The sprite atlas on the card: one array texture, and how it gets more layers.
export function atlasStore(side) {
    // An empty atlas, bound to TEXTURE0; the caller owns the previous one.
    function create(gl, pages) {
        const texture = gl.createTexture();
        if (!texture) throw new Error('WebGL2 atlas allocation failed');
        gl.activeTexture(gl.TEXTURE0);
        gl.bindTexture(gl.TEXTURE_2D_ARRAY, texture);
        gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
        gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
        gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
        gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
        gl.texStorage3D(gl.TEXTURE_2D_ARRAY, 1, gl.RGBA8, side, side, pages);
        return texture;
    }
    function requireLayers(gl, pages) {
        if (gl.getParameter(gl.MAX_ARRAY_TEXTURE_LAYERS) < pages)
            throw new Error('WebGL2 atlas layer budget unavailable');
    }
    // A larger atlas with every layer of `previous`. The card copies them, so
    // the page needs no copy of its own. `previous` is the caller's to delete.
    function extend(gl, previous, layers, pages, check) {
        requireLayers(gl, pages);
        const texture = create(gl, pages), frame = gl.createFramebuffer();
        try {
            if (!frame) throw new Error('WebGL2 atlas copy unavailable');
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER, frame);
            for (let layer = 0; layer < layers; layer++) {
                gl.framebufferTextureLayer(gl.READ_FRAMEBUFFER, gl.COLOR_ATTACHMENT0, previous, 0, layer);
                gl.copyTexSubImage3D(gl.TEXTURE_2D_ARRAY, 0, 0, 0, layer, 0, 0, side, side);
            }
            check();
            return texture;
        } catch (error) {
            gl.deleteTexture(texture);
            throw error;
        } finally {
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER, null);
            gl.deleteFramebuffer(frame);
        }
    }
    return { create, requireLayers, extend };
}
