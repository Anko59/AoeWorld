// Startup metadata belongs in the browser's JSON parser, outside the renderer.
// Preserve required types, numeric bounds and duplicate-field rejection.
const string = value => {
  if (typeof value !== 'string' || /[\uD800-\uDFFF]/u.test(value)) throw Error('invalid manifest string');
  return value;
};
const integer = (value, min, max) => {
  if (!Number.isInteger(value) || value < min || value > max) throw Error('invalid manifest integer');
  return value;
};
const u16 = value => integer(value, 0, 65535);
const u32 = value => integer(value, 0, 4294967295);
const i32 = value => integer(value, -2147483648, 2147483647);
const array = value => {
  if (!Array.isArray(value)) throw Error('invalid manifest array');
  return value;
};

// JSON.parse has already validated the grammar. Walk only structural tokens,
// keeping the names of open objects instead of tokenizing every frame at once.
function nextNonSpace(text, at) {
  while (text.charCodeAt(at) <= 32) at++;
  return at;
}
function closingQuote(text, start) {
  let end = text.indexOf('"', start);
  while (text.charCodeAt(end - 1) === 92) {
    let slash = end - 1;
    while (text.charCodeAt(slash - 1) === 92) slash--;
    if ((end - slash) % 2 === 0) break;
    end = text.indexOf('"', end + 1);
  }
  return end;
}
function uniqueKeys(text) {
  const tokens = /[{}\[\]"]/g;
  const stack = [];
  while (tokens.test(text)) {
    const at = tokens.lastIndex;
    const token = text[at - 1];
    if (token === '"') {
      const end = closingQuote(text, at);
      tokens.lastIndex = end + 1;
      const keys = stack[stack.length - 1];
      if (keys && text[nextNonSpace(text, end + 1)] === ':') {
        const raw = text.slice(at, end);
        const key = string(raw.includes('\\') ? JSON.parse(text.slice(at - 1, end + 1)) : raw);
        if (keys.has(key)) throw Error('duplicate manifest field');
        keys.add(key);
      }
    } else if (token === '{' || token === '[') {
      // A container at the depth limit can itself be empty.
      if (stack.length === 128 && text[nextNonSpace(text, at)] !== (token === '{' ? '}' : ']'))
        throw Error('manifest nesting limit');
      stack.push(token === '{' ? new Set() : null);
    } else {
      stack.pop();
    }
  }
}

// Native frame sources carry [file, offset, length]. PNG sources carry [colour, player].
export function thumbnail_part(source, [x, y, width, height], [anchor_x, anchor_y], dx, dy, scale) {
  const frame = { x, y, width, height, anchor_x, anchor_y };
  if (source.length === 3) frame.bytes = source;
  else frame.images = source;
  return { frame, dx, dy, scale };
}
export function install_thumbnails(recipes) {
  window.aoeNavigation?.strategic?.installSprites?.(recipes);
}

export function parse_manifest(bytes) {
  const text = new TextDecoder('utf-8', { fatal: true }).decode(bytes);
  // The fetcher gives this parser the whole owned response. Release those
  // bytes before allocating the projected frame lists on browsers that can.
  if (bytes.byteLength === bytes.buffer.byteLength) bytes.buffer.transfer?.(0);
  const data = JSON.parse(text);
  uniqueKeys(text);
  string(data.converter);
  string(data.input_hash);
  const pages = array(data.pages).map(page => {
    for (const field of ['color_hash','player_hash','shadow_hash','outline','outline_hash']) string(page[field]);
    return [string(page.color),string(page.player),string(page.shadow),u16(page.width),u16(page.height)];
  });
  const frames = array(data.frames).map(frame => {
    string(frame.source_hash);
    const native = frame.native == null ? null :
      [u16(frame.native.chunk),u32(frame.native.offset),u32(frame.native.length)];
    return [string(frame.source),u32(frame.frame),u16(frame.page),u16(frame.x),u16(frame.y),
      u16(frame.width),u16(frame.height),i32(frame.anchor_x),i32(frame.anchor_y),native];
  });
  const chunks = array(data.chunks).map(chunk => [string(chunk.file),string(chunk.hash),u32(chunk.bytes)]);
  const seen = new Set();
  const terrains = array(data.terrains).map(t => {
    const id=integer(t.id,0,199),size=array(t.size),period=array(t.period);
    if(seen.has(id)||size.length!==2||period.length!==2)throw Error('invalid terrain recipe');seen.add(id);
    return [id,string(t.source),...size.map(n=>integer(n,16,4096)),...period.map(n=>integer(n,1,256))];
  });
  if(terrains.length>200)throw Error('too many terrain recipes');
  const finite = value => {
    if (!Number.isFinite(value)) throw Error('invalid manifest number');
    return value;
  };
  const animals = array(data.animals ?? []).map(a => {
    if (typeof a.terminal !== 'boolean') throw Error('invalid animal clip');
    return [u16(a.pose),integer(a.unit,-32768,32767),u32(a.sprite),u16(a.cells),u16(a.frames),
      u16(a.angles),finite(a.seconds),finite(a.replay),a.terminal];
  });
  if(animals.length>1024)throw Error('too many animal clips');
  return [u16(data.version),string(data.building_data),pages,frames,chunks,terrains,animals];
}

export function parse_content(bytes, actorCount) {
  if (bytes.length > 32768) throw Error('game content exceeds startup budget');
  const data = document(new TextDecoder('utf-8', { fatal: true }).decode(bytes));
  const source = array(data.rules);
  if (source.length !== 6) throw Error('invalid startup rule header');
  const header = source.slice(0, 5).map(i32);
  const bytesOfRules = atob(string(source[5]));
  if (bytesOfRules.length !== header[4]) throw Error('invalid startup rule size');
  const rules = new Int32Array(5 + bytesOfRules.length);
  rules.set(header);
  for (let i = 0; i < bytesOfRules.length; i++) rules[5 + i] = bytesOfRules.charCodeAt(i);
  const actors = array(data.actors);
  if (actors.length !== actorCount) throw Error('invalid actor content count');
  const words = actors.flatMap(actor => {
    const row = array(actor);
    if (row.length !== 4) throw Error('invalid actor content record');
    const stride = integer(row[1],1,255);
    // Untimed native direction rows can also contain several projectile pitch cells.
    // The Rust loader still checks all four words against the compiled DAT catalog.
    return [u32(row[0]), stride, integer(row[2],0,65535), integer(row[3],0,255)];
  });
  const tooltips = array(data.researchTooltips);
  if (tooltips.length !== rules[2] || !tooltips.every(value =>
    typeof value === 'string' && value.trim().length > 0 && value.length <= 400
  )) throw Error('invalid research tooltips');
  return [rules, new Uint32Array(words), tooltips];
}

export function install_research_tooltips(tooltips) {
  window.aoeBuildings?.setResearchTooltips(tooltips);
}

export function install_civilisation_world(world) {
  window.aoeCivilisations?.world(world?.toString());
}

function document(text) {
  const data = JSON.parse(text);
  uniqueKeys(text);
  return data;
}
const chunk = data => [i32(data.x),i32(data.y),string(data.payload_hex)];
export function parse_chunk(text) { return chunk(document(text)); }
export function parse_chunks(text) { return array(document(text)).map(chunk); }
export function parse_bounds(text, hash) {
  const data = document(text);
  const min = integer(data.minimum_height_level, -32768, 32767);
  const max = integer(data.maximum_height_level, -32768, 32767);
  if (string(data.content_hash) !== hash || min > max) throw Error('invalid map height bounds');
  return [min,max];
}
