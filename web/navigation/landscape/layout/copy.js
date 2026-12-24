// Keeps the numbers of a list the game sends again and again: the list itself is
// a view of WASM memory that expires on return. A late game sends megabytes
// several times a second, so each copy uses the memory of the one before.
export function createCopy() {
  let held = new Float64Array(0), values = held;
  return {
    // The numbers last taken; the next take() overwrites them.
    get values() { return values; },
    // False, and nothing is copied, when they are the same as before.
    take(next) {
      const { length } = next;
      let at = 0;
      if (length === values.length) while (at < length && next[at] === values[at]) at++;
      if (at === length && length === values.length) return false;
      // Some room to grow, and the space given back when a crowd leaves.
      if (length > held.length || length * 4 < held.length) held = new Float64Array(length + (length >> 2));
      values = held.subarray(0, length);
      values.set(next);
      return true;
    },
  };
}
