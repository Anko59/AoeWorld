// Reserve one exact bounded chunk, then cancel incomplete or excessive streams.
export async function fetch_chunk(name, expected, digest, verified) {
    const file = name.startsWith('buildings/actors/') ? name.slice(17) :
        name.startsWith('buildings/') ? name.slice(10) :
        name.startsWith('civilisations/') ? name.slice('civilisations/'.length) : name;
    if (!/^[a-zA-Z0-9_.-]+\.bin$/.test(file) ||
        !/^[a-f0-9]{64}$/i.test(digest) || !Number.isInteger(expected) || expected <= 0 || expected > 67108864)
        throw Error('Invalid native chunk request');
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 10000);
    let reader;
    try {
        // The manifest digest distinguishes packs sharing a component path.
        // Revisited bytes still pass the ordinary BLAKE3 check in the caller.
        const response = await fetch(`/asset-pack/${name}?digest=${digest}`, {
            signal: controller.signal, cache: verified ? 'force-cache' : 'default',
        });
        if (!response.ok || !response.body) throw Error('Native chunk unavailable');
        const length = response.headers.get('Content-Length');
        if (length !== null && Number(length) !== expected) throw Error('Native chunk length mismatch');
        reader = response.body.getReader();
        const output = new Uint8Array(expected);
        let at = 0;
        for (;;) {
            const {done,value} = await reader.read();
            if (done) break;
            if (!(value instanceof Uint8Array) || value.length > expected - at)
                throw Error('Native chunk exceeds byte budget');
            output.set(value,at); at += value.length;
        }
        if (at !== expected) throw Error('Truncated native chunk');
        return output;
    } finally {
        clearTimeout(timer);
        controller.abort();
        if (reader) await reader.cancel().catch(() => {});
    }
}
