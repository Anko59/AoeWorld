// Card positions use the same one-based buttons that the simulation loads.
import units from './units.js';
import buildings from './buildings.js';

export const gridKeys = 'QWERTASDFGZXCVB';

function slots(rows, page = 0) {
  const positions = rows.map(row => [row[1], row.at(-1) - 1 - page * gridKeys.length]);
  return Object.fromEntries(positions.filter(([, cell]) => gridKeys[cell])
    .map(([kind, cell]) => [kind, gridKeys[cell]]));
}

export const buildSlots = { economy: slots(buildings), military: slots(buildings, 1) };
export const trainingCells = slots(units);
