import { collapseSound, initOrderSounds, soundUpdate } from './sound/events.js';
import { initReserve } from '/interface/steward/reserve.js';
import { actorLabels } from '/interface/dom/actors.js';
import { set, attribute } from '/interface/dom/update.js';
import { initBuildings } from '/interface/buildings.js';
import { initArt, playerTint, icon as packIcon } from '/interface/ui-art.js';
import { actorKind, isBuilding, names } from '/interface/menu/catalog.js';
import { initSteward, initVassal } from '/interface/steward/panel.js';
import { initCaptainPanel } from '/interface/captain-panel.js';
import { initGovernor } from '/interface/governor/panel.js';
import { initManagerCard } from '/interface/hierarchy/mount.js';
import { initAlerts } from '/interface/alerts/feed.js';
import { initAbbot } from '/interface/abbot/panel.js';
import { initRanger } from '/interface/ranger/panel.js';
import { updateDetails } from '/interface/details.js';
import { initPause } from '/interface/pause.js';
import { initSpectator } from '/interface/spectate/panel.js';
import { initSaveGame } from '/interface/saves.js';
import { initRelics } from '/interface/relics/panel.js';
import { initDiplomacy } from '/interface/diplomacy/panel.js';
import { initPlayerCivilisations } from '/interface/diplomacy/civilisations.js';
import { initActivity } from '/interface/activity/panel.js';
import { initCamps } from '/interface/camp/window.js';
import { updateButtonTooltip } from '/interface/controls/tooltip.js';
// Original interface artwork and DOM presentation. Authoritative values arrive
// from Rust at most four times per second; no frame loop or gameplay rules here.
const icon = name => name === 'relic' ? packIcon('units',285,'gold') : packIcon('resources',name,name);
const byId = id => document.getElementById(id);
const text = (id,value) => { const node = byId(id); if (node) set(node, 'textContent', String(value)); };

const duration = minutes => minutes < 1 ? 'lasts under a minute' : minutes < 120 ? `lasts ${Math.floor(minutes)} min` : `lasts ${Math.floor(minutes / 60)} hours`;

export function initInterface() {
  initPlayerCivilisations();
  initBuildings();
  initCamps();
  initActivity();
  initRelics();
  initDiplomacy();
  initSteward();
  initVassal();
  initManagerCard();
  initAlerts((x, y) => window.aoeNavigation?.views?.go(x, y));
  initGovernor();
  initAbbot();
  initRanger();
  initCaptainPanel();
  initArt();
  const scene = () => byId('scene');
  const menu = byId('game-menu');
  byId('menu-toggle').addEventListener('click', () => {
    window.dispatchEvent(new Event('blur'));
    menu.showModal();
  });
  byId('resume-game').addEventListener('click', () => { menu.close(); scene().focus(); });
  byId('quit-game').addEventListener('click', () => { menu.close(); window.aoeStart.menu(); });
  byId('reconnect').addEventListener('click', () => menu.close());
  initPause(menu);
  initSaveGame();
  initSpectator();
  let drag = null;
  const box = byId('drag-box');
  document.addEventListener('pointerdown', event => { if (event.target===scene() && event.button===0) drag=[event.clientX,event.clientY]; });
  document.addEventListener('pointermove', event => {
    if (!drag) return;
    const width=Math.abs(event.clientX-drag[0]), height=Math.abs(event.clientY-drag[1]);
    box.hidden = width<4 && height<4;
    Object.assign(box.style,{left:`${Math.min(drag[0],event.clientX)}px`,top:`${Math.min(drag[1],event.clientY)}px`,width:`${width}px`,height:`${height}px`});
  });
  for (const event of ['pointerup','pointercancel','lostpointercapture']) document.addEventListener(event,()=>{ drag=null;box.hidden=true; });
  let bottom = 208;
  const panel = byId('bottom-panel');
  new ResizeObserver(() => {
    bottom = panel.getBoundingClientRect().height || 208;
  }).observe(panel);
  const treasury = initReserve();
  const labels = actorLabels(icon, playerTint);
  initOrderSounds(scene);
  const update = state => {
    soundUpdate(state, bottom);
    const amount = value => Number(value).toLocaleString('en-US');
    const gathererWord = resource => resource === 'food' ? 'gatherers' : 'villagers';
    const falls = state.foodLasts >= 0 && state.stockpile[1] > 0, lasts = duration(state.foodLasts);
    ['wood','food','gold','stone'].forEach((resource,index) => {
      text(`stockpile-${resource}`,state.stockpile[index]); text(`workers-${resource}`,state.workers[index]);
      const name = resource[0].toUpperCase() + resource.slice(1);
      const income = state.income?.[resource];
      const parts = [`${name}: ${amount(state.stockpile[index])}`, `${amount(state.workers[index])} ${gathererWord(resource)}`];
      if (state.kept) parts.push(amount(state.kept[index]) + ' in reserve · Click to manage');
      if (income !== undefined) parts.push(`+${amount(income)}/min`);
      if (resource === 'wood' && state.woodUpkeep) parts.push(`Upkeep of old buildings −${amount(state.woodUpkeep)}/min`);
      if (resource === 'wood' && state.woodUpkeepShortage) parts.push('Too little wood for upkeep, which leaves the last 100: these buildings, except Town Centers, train and research at half speed');
      if (resource === 'food') parts.push(`Army upkeep −${amount(state.foodUpkeep)}/min`);
      if (resource === 'food' && state.foodSpoils) parts.push(`Large store spoils −${amount(state.foodSpoils)}/min`);
      if (resource === 'food' && falls) parts.push(`At this rate the food ${lasts}`);
      if (resource === 'food' && state.foodUpkeepShortage) parts.push('Army food shortage: recruitment blocked, soldiers desert until the army is fed');
      const counter = byId(`counter-${resource}`);
      if (counter) updateButtonTooltip(counter, parts.join(' · '), name);
    });
    text('food-upkeep',`−${state.foodUpkeep}/min`);
    set(byId('food-upkeep-shortage'), 'hidden', !state.foodUpkeepShortage);
    text('wood-upkeep',`−${state.woodUpkeep}/min`);
    set(byId('wood-upkeep'), 'hidden', !state.woodUpkeep);
    set(byId('wood-upkeep-shortage'), 'hidden', !state.woodUpkeepShortage);
    text('food-lasts', lasts);
    set(byId('food-lasts'), 'hidden', !falls || state.foodUpkeepShortage);
    byId('food-lasts').classList.toggle('soon', state.foodLasts < 5);
    text('population',state.population.join('/'));
    const population = byId('counter-population');
    if (population) updateButtonTooltip(population, `Population: ${amount(state.population[0])}/${amount(state.population[1])} · ${amount(state.population[1] - state.population[0])} free`, 'Population');
    const clock = byId('game-clock');
    if (clock) updateButtonTooltip(clock, `Game time: ${String(Math.floor(state.seconds / 60)).padStart(2, '0')}:${String(Math.floor(state.seconds % 60)).padStart(2, '0')}`, 'Game clock');
    updateButtonTooltip(byId('idle-villagers'), `Idle villagers and fishing ships: ${amount(state.idleVillagers)} · . finds the next · Ctrl+click selects them all`, 'Idle villagers and fishing ships (.)');
    updateButtonTooltip(byId('idle-military'), `Idle military: ${amount(state.idleMilitary)} · , finds the next · Ctrl+click selects all idle military`, 'Idle military (,)');
    text('idle-villager-count',state.idleVillagers);
    set(byId('idle-villagers'), 'disabled', state.idleVillagers===0);
    byId('idle-villagers').classList.toggle('has-idle',state.idleVillagers>0);
    text('idle-military-count',state.idleMilitary);
    set(byId('idle-military'), 'disabled', state.idleMilitary===0);
    byId('idle-military').classList.toggle('has-idle',state.idleMilitary>0);
    const minutes=Math.floor(state.seconds/60), seconds=state.seconds%60;
    text('game-clock',`${String(minutes).padStart(2,'0')}:${String(seconds).padStart(2,'0')}`);
    if (!byId('game-error').hasAttribute('data-client-fatal')) {
      text('connection',state.status);
      byId('game-notice').classList.toggle('connected',state.status==='connected');
    }
    window.aoeBuildings.selection(state);
    attribute(scene(),'data-actors',JSON.stringify(state.actors));
    attribute(scene(),'data-village-art',state.art?'native':'markers');
    labels.health(state.actors.filter(a=>a.selected && a.hp>0 && !isBuilding(a.kind)));
    const onMap = a => a.hp>0 && a.x>0 && a.y>54 && a.y<innerHeight-bottom;
    labels.idle(state.actors.filter(a=>onMap(a) && a.owned && a.task==='Idle' && (a.kind==='Villager' || a.kind==='FishingShip')));
    labels.loads(state.actors.filter(a=>onMap(a) && a.load));
  };
  window.aoeInterface = { details: updateDetails, fell: (kind, x, y) => collapseSound(actorKind(kind), x, y), numeric(values,status) {
    const tasks=['Idle','Moving','Gathering','Carrying','Returning to drop-off','Attacking','Dying','Building','Farming','Hunting','Shepherding','Fishing','Seeding','Idle','Fleeing','Attacking','Dying','Carcass','Packing','Unpacking','Deserting'];
    const resources=['food','wood','gold','stone',''];
    const state={stockpile:values.slice(0,4),population:values.slice(4,6),workers:values.slice(6,10),seconds:values[10],art:values[11]===1,status,actors:[],selected:[],queue:null,trainingRows:[]};
    state.idleVillagers=values[13];
    state.idleMilitary=values[14];
    state.foodUpkeep=values[15];
    state.foodSpoils=values[51];
    state.foodUpkeepShortage=values[16]===1;
    // Income per minute: wood, food, gold, stone (the owner's last twelve five-second buckets).
    state.income={wood:values[17],food:values[18],gold:values[19],stone:values[20]};
    [state.woodUpkeep, state.woodUpkeepShortage] = [values[33], values[34] === 1];
    // The selected building's own: minutes it is still free, then wood a minute (0 = never costs).
    state.upkeep = { free: values[35], wood: values[36] };
    state.foodLasts=values[37];
    treasury(values[38], values.slice(39,43), values.slice(43,47), values.slice(47,51), state.stockpile);
    state.kept = values.slice(43,47);
    const headerLength = 52;
    const [speed,tickHz,baseAttack,reload,sight,...bonuses]=Array.from(values.subarray(21,33));
    const details={speed,tickHz,baseAttack,reload,sight,bonuses};
    let at=headerLength;
    for (let index=0;index<values[12];index++,at+=19) {
      const [id,kind,x,y,selected,task,resource,amount,hp,maxHp,attack,melee,pierce,head,capacity,range,player,owned,colour]=values.subarray(at,at+19);
      const key = actorKind(kind);
      const taskName = key === 'FishingShip' && tasks[task] === 'Farming' ? 'Fishing' : tasks[task];
      const load = key === 'Monk' && resource === 5
        ? ['relic', '']
        : key === 'Villager' && amount ? [resources[resource], amount] : null;
      state.actors.push({id,player,owned:!!owned,kind:key,x,y,selected:!!selected,hp,maxHp,attack,head,task:taskName,load,colour});
      if (selected) state.selected.push({id,player,owned:!!owned,colour,kind:key,name:names[key],task:taskName,resource:resources[resource],amount,hp,maxHp,attack,melee,pierce,capacity,range,...details});
    }
    while (at < values.length) {
      const [id, kind, length, elapsed, total] = values.subarray(at, at + 5);
      at += 5;
      const entries = [];
      // Each entry: low id, high id, kind, and its full duration in seconds.
      for (let i = 0; i < length; i++, at += 4) {
        entries.push(Array.from(values.subarray(at, at + 4)));
      }
      if (state.selected.length === 1) state.queue = { id, elapsed, total, entries };
      else state.trainingRows.push({ id, kind, entries, elapsed, total });
    }
    update(state);
  }};
}
