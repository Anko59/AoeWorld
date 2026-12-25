import { worldPickerView } from '../world-picker.js';

export function setupView({ logo, colours }) {
  return `
    <section id="skirmish-setup" class="entry-screen" aria-labelledby="setup-title" hidden>
      <header class="setup-heading"><h1 id="setup-title">Game Setup</h1>${logo}</header>
      <form id="skirmish-form" class="walnut-panel">
        <div class="setup-columns">
          <section class="colour-panel" aria-labelledby="colour-title"><h2 id="colour-title">Your colour</h2>
            <div class="colour-grid" role="radiogroup" aria-label="Player colour">${colours.map(([name, hex], index) => `<label class="colour-option" style="--swatch:${hex}"><input type="radio" name="player-colour" value="${name}" aria-label="${name[0].toUpperCase() + name.slice(1)}" ${index === 0 ? 'checked' : ''}><span class="colour-swatch" aria-hidden="true"></span><span>${name[0].toUpperCase() + name.slice(1)}</span></label>`).join('')}</div>
            <div class="banner-preview"><span id="player-banner" aria-hidden="true"></span><div><span class="eyebrow">YOUR COLOUR</span><strong id="colour-name">Blue</strong></div></div>
            <div id="civilisation-setup" hidden>
              <label for="start-civilisation">Your civilisation</label>
              <button id="start-civilisation" type="button"></button>
              <button id="setup-tech-tree" type="button" class="quiet-button">View tech tree</button>
            </div>
          </section>
          <section class="map-panel" aria-labelledby="map-title"><h2 id="map-title">Choose your map</h2>
            <div class="parchment-panel">
              <div class="map-heading"><strong id="chosen-location">Custom location</strong><div class="locator-coordinates">
                <label>Lat <input id="start-latitude" aria-label="Starting latitude" value="48.8566" readonly></label>
                <label>Lon <input id="start-longitude" aria-label="Starting longitude" value="2.3522" readonly></label>
              </div></div>
              ${worldPickerView()}
            </div>
          </section>
          <section class="match-panel" aria-labelledby="match-title">
            <h2 id="match-title">Match settings</h2>
            <div class="coordinate-row size-row">
              <label>Map size <span>real landscape per side</span>
                <select id="start-size" aria-label="Map size" required>
                  <option value="30">Tiny · 30 km square</option>
                  <option value="120">Small · 120 km square</option>
                  <option value="480" selected>Large · 480 km square</option>
                  <option value="960">Country · 960 km square</option>
                  <option value="1920">Giant · 1,920 km square</option>
                  <option value="20000">Whole world</option>
                </select>
              </label>
              <label>Scale <span>compression to one</span>
                <input id="start-scale" aria-label="Map compression" type="number" min="1" max="10000" step="0.001" value="30" required>
              </label>
              <label>Opponents <span id="opponents-note">AI players, standard start</span>
                <input id="start-opponents" aria-label="AI opponents" type="number" min="0" max="500" step="1" value="7" required>
              </label>
            </div>
            <label class="victory-option">
              <input id="start-relic-victory" type="checkbox"> Relic victory
              <span>Hold every relic for 200 years</span>
            </label>
            <fieldset id="opponent-levels" hidden>
              <legend>AI thinking time</legend>
              <p id="opponent-levels-note"></p>
              <label class="opponent-level">Every AI player <select id="all-levels" aria-label="Level of every AI player"></select></label>
              <details>
                <summary>Each AI player</summary>
                <div id="opponent-level-rows"></div>
              </details>
            </fieldset>
            <details id="opponent-civilisations" hidden>
              <summary>Opponent civilisations</summary>
              <div id="opponent-civilisation-rows"></div>
            </details>
          </section>
        </div>
        <div class="setup-actions"><button id="setup-back" class="button-compact" type="button">Back to menu</button><p id="setup-status" role="status">Connecting to your world…</p><button id="start-game" class="button-large button-primary" type="submit" disabled>Start Game</button></div>
      </form>
    </section>
`;
}
