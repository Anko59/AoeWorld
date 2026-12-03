import { setupView } from './setup/view.js';

export const colours = [
  ['blue', '#0000ff'], ['red', '#ff0000'], ['green', '#00ff00'], ['yellow', '#ffff00'],
  ['cyan', '#00ffff'], ['purple', '#ff00ff'], ['grey', '#808080'], ['orange', '#ff8000'],
];

export const presets = [
  ['paris', 'Paris basin', 'Rivers & open country', 48.8566, 2.3522],
  ['alps', 'Alps', 'Peaks & mountain valleys', 46.6, 10.5],
  ['brittany', 'Brittany coast', 'Headlands & Atlantic shores', 48.39, -4.49],
  ['finland', 'Finnish lakeland', 'Forests & inland waters', 61.5, 25.5],
  ['france', 'France', 'All of mainland France · 16,000 tiles', 46.6, 2.5],
];

// A preset that names its own size: France is a whole country at 30:1.
export const presetSizes = { france: '960' };

export const cinematicShots = ['shot1-king', 'shot2-ship', 'shot3-cavalry', 'shot4-castle'];

const logo = '<img class="start-wordmark" src="/art/wordmark.webp" alt="AoeWorld" width="1200" height="327">';
const rule = '<div class="gold-rule" aria-hidden="true"><span>✦</span></div>';

export function views() {
  return `
    <section id="entry-intro" class="entry-screen" aria-label="Opening cinematic" hidden>
      <div class="intro-paintings" aria-hidden="true">${cinematicShots.map((name, index) =>
        `<div class="intro-shot${index === 0 ? ' active entered' : ''}" data-playback="poster"><img alt="" width="1280" height="720"><video muted playsinline preload="auto" data-poster="/art/cinematic/${name}-poster.jpg" data-src="/art/cinematic/${name}.webm" tabindex="-1"></video></div>`).join('')}</div>
      <div class="intro-shade"></div>
      <div class="intro-caption"><span class="eyebrow">A WORLD AWAITS</span><p id="intro-line">Every story begins with a place.</p></div>
      <div class="intro-title">${logo}${rule}<p>A world to discover. A history to shape.</p></div>
      <button id="skip-cinematic" class="button-compact" type="button">Skip intro <span>· any key or click</span></button>
    </section>
    <section id="main-menu" class="entry-screen" aria-label="Main menu" hidden>
      <div class="menu-rail">
        ${logo}<p class="eyebrow menu-subtitle">A WORLD TO DISCOVER</p>${rule}
        <nav aria-label="Game modes">
          <button id="single-player" class="button-large button-primary" type="button"><span aria-hidden="true">⚔</span> Single Player <span aria-hidden="true">›</span></button>
          <button id="load-game" class="button-large" type="button"><span aria-hidden="true">⚑</span> Load Game <span aria-hidden="true">›</span></button>
          ${['Multiplayer', 'Campaign', 'Settings'].map(name => `<button class="button-large" type="button" disabled>${name}<small>Coming later</small></button>`).join('')}
        </nav>
        ${rule}<p class="menu-note">Choose your colours.<br>Chart your corner of the world.</p>
      </div>
      <div class="menu-caption"><span class="eyebrow">THE ROYAL ARCHIVE</span><p>The world is yours to unfold.</p></div>
      <footer class="start-footer"><span>AOEWORLD</span><span>SINGLE PLAYER SKIRMISH</span></footer>
    </section>
    ${setupView({ logo, colours, presets })}
    <section id="load-menu" class="entry-screen" aria-labelledby="load-title" hidden>
      <header class="setup-heading">${logo}<span class="eyebrow">SINGLE PLAYER · SAVED GAMES</span><h1 id="load-title">Load Game</h1></header>
      <div class="walnut-panel saves-panel"><p id="saves-status" role="status"></p><ul id="saves-list"></ul>
        <div class="setup-actions"><button id="load-back" class="button-compact" type="button">‹ Back to menu</button></div></div>
      <footer class="start-footer"><span>RESUME WHERE YOU LEFT OFF.</span><span>AOEWORLD</span></footer>
    </section>
    <section id="loading-screen" class="entry-screen" aria-labelledby="loading-title" hidden>
      <div id="loading-art" class="loading-art" aria-hidden="true" hidden><div class="loading-art-slide"></div><div class="loading-art-slide"></div><span class="loading-art-caption"></span></div>
      <div class="loading-content">${logo}${rule}<span class="eyebrow">YOUR WORLD IS TAKING SHAPE</span><h1 id="loading-title">Preparing your landscape</h1>
        <p id="loading-location"></p><div id="loading-progress" role="progressbar" aria-label="Map preparation progress"><span></span></div>
        <p id="loading-estimate" aria-hidden="true"></p>
        <p id="loading-phase" role="status" aria-live="polite">Submitting your map request…</p>
        <button id="loading-cancel" class="button-large" type="button" disabled>Cancel</button>
        <p id="loading-error" role="alert" hidden></p><button id="loading-back" class="button-large" type="button" hidden>Back to setup</button>
      </div>
      <div class="loading-tip">${rule}<span class="eyebrow">FIELD NOTES</span><p id="loading-tip">Use the minimap to find your way across the landscape.</p></div>
    </section>`;
}
