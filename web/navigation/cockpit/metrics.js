const resources = ['Food', 'Wood', 'Gold', 'Stone'];
const resourceColours = ['#a73545', '#8b552e', '#886000', '#586574'];
const forces = ['Infantry', 'Ranged', 'Cavalry', 'Siege', 'Other'];
const forceColours = ['#71502f', '#35704a', '#2b6494', '#a45327', '#766099'];
const gauge = i => row => row.gauges[i];
const flow = (key, i) => row => [[row.tick, row.average?.[key]?.[i] ?? null]];
const gauges = start => i => gauge(start + i);
const collection = (names, colours, sources) => names.map((name, i) => ({ name, colour: colours[i], source: sources(i) }));

export const views = {
  economy: [
    { key: 'stock', title: 'Stockpile', hint: 'Each line is scaled to its own peak.', normalize: true,
      series: collection(resources, resourceColours, gauges(0)) },
    { key: 'rate', title: 'Collected per minute', averaged: true,
      hint: 'Resources delivered to drop sites per minute, averaged over the last minute of complete samples.',
      series: collection(resources, resourceColours, i => flow('rate', i)) },
    { key: 'pop', title: 'Population',
      series: collection(['Used', 'Cap', 'Villagers'], ['#2b6494', '#71502f', '#35704a'], gauges(4)) },
    { key: 'productivity', title: 'Collected per villager-minute', averaged: true,
      hint: 'Villager deliveries per villager-minute alive, averaged over the last minute of complete samples. Includes sheltered and embarked villagers.',
      series: collection(resources, resourceColours, i => flow('productivity', i)) },
  ],
  military: [
    { key: 'kills', cumulative: true, title: 'Units killed and lost', hint: 'Kills include observed encounters. Losses include wildlife and cargo deaths. Voluntary removals are separate.',
      series: collection(['Kills', 'Losses', 'Cargo losses', 'Voluntary removals'], ['#35704a', '#a73545', '#766099', '#71502f'], gauges(10)) },
    { key: 'value', title: 'Army replacement value', hint: 'Total adds food, wood, gold and stone with equal weight.',
      series: collection([...resources, 'Total'], [...resourceColours, '#2b6494'], gauges(5)) },
    { key: 'army', title: 'Army by type', series: collection(forces, forceColours, gauges(0)) },
  ],
  territory: [
    { key: 'tiles', title: 'Land held', hint: 'Tiles held by completed buildings and active domains. Nearest source wins an overlap. The full map includes water.',
      series: collection(['Tiles'], ['#35704a'], gauges(0)) },
    { key: 'share', title: 'Share of map', percent: true,
      series: [{ name: '% of map', colour: '#2b6494', source: row => row.gauges[1].map(([tick, ppm]) => [tick, ppm / 10000]) }] },
  ],
};

export const encounters = {
  key: 'encounters', cumulative: true, title: 'Observed outcomes with opponent',
  hint: 'Hostile and neutral describe the attacking side’s stance at the time of each death.',
  series: collection(['Kills · hostile', 'Kills · neutral', 'Losses · hostile', 'Losses · neutral'],
    ['#35704a', '#2b6494', '#a73545', '#766099'], i => row => [[row.tick, row.encounter?.[i] ?? null]]),
};
