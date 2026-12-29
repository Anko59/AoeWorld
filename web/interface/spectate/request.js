/** This page only watches: no realm is its own. */
export const watching = () => new URLSearchParams(location.search).has('spectate');

// A recorded game may be played on a part of a map, under the address of the
// whole map: a spectator's page never takes ground the browser kept.
export const mapRequest = () => ({
  cache: watching() ? 'no-store' : 'default',
});
