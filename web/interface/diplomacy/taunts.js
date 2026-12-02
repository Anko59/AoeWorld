const calls = [
  '', 'Yes', 'No', 'Request food', 'Request wood', 'Request gold', 'Request stone',
  'Sigh', 'Praise the others', 'Express surprise', 'Back to the Dark Age',
  'Laugh', 'Under an early attack', 'Connection trouble', 'Ready to start',
  'Lower your weapon', 'Enemy spotted', 'Good news', 'Request a Monk',
  'It has been a while', 'Tease the other player', 'Threaten their town',
  'Back away', 'A raiding party is coming', 'Express frustration', 'Issue a challenge',
  'Call out a Wonder', 'The match is taking a while', 'The other side looks worse',
  'Villager call', 'Monk chant', 'Attack an enemy', 'Stop making extra Villagers',
  'Make extra Villagers', 'Start a navy', 'Stop naval production',
  'Wait for the attack signal', 'Build a Wonder', 'Request spare resources',
  'Request an alliance', 'Request hostility', 'Request neutrality',
  'Ask their current age', 'Ask their strategy', 'Ask about their resources',
  'Retreat', 'Signal their army', 'Attack toward the flare', 'Ask for help defending',
  'Build a forward base at the flare', 'Fortify the flare location',
  'Keep their army close', 'Build a Market at the flare', 'Rebuild at the flare',
  'Wall between the flares', 'Wall their town', 'Train counters', 'Stop training counters',
  'Prepare to share all resources', 'Stop sending extra resources', 'Prepare a large army',
];

const forces = [
  'Militia', 'Archers', 'Skirmishers', 'Archers and Skirmishers', 'Scout Cavalry',
  'Men-at-Arms', 'Eagle Scouts', 'Towers', 'Crossbowmen', 'Cavalry Archers',
  'unique units', 'Knights', 'Battle Elephants', 'Scorpions', 'Monks',
  'Monks and Mangonels', 'Eagle Warriors', 'Halberdiers and Rams',
  'Elite Eagle Warriors', 'Arbalests', 'Champions', 'Galleys', 'Fire Galleys',
  'Demolition Rafts', 'War Galleys', 'Fire Ships', 'unique warships',
];

const commands = [
  ...calls,
  ...Array.from({ length: 8 }, (_, at) => `Attack player ${at + 1}`),
  'Remove the object at the flare', 'Remove excess Villagers', 'Remove excess warships',
  'Train infantry', 'Train cavalry', 'Train ranged units', 'Train warships',
  ...forces.map(force => `Attack with ${force}`),
  'Cut trees at the flare with an Onager', 'Keep fighting', 'Allow resignation',
];

export function tauntLabel(code) { return commands[code]; }

export function tauntOptions() {
  return commands.slice(1).map((label, index) => {
    const code = index + 1;
    return new Option(`${code} · ${label}`, String(code));
  });
}
