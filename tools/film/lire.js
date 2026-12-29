// Lit la video de /chars "Film" et dit quels caracteres le jeu a dessines.
//   node lire.js video.mp4 [autre.mp4 ...] sortie.json
//   node lire.js --essai          (fabrique une petite video et la relit)
// Node 18 ou plus, et ffmpeg. Rien ne sort du PC : la sortie ne contient que des codes.
'use strict';
const { spawn, spawnSync } = require('child_process');
const fs = require('fs'), os = require('os'), path = require('path');
const FFMPEG = process.env.FFMPEG || 'ffmpeg';

const KNOWN = 'C0-FF,410-447,13A0-13B1,16A0-16F0,7063,9748,9B81,9B83,B000-B007,C600-C607';
const UNKNOWN = `4FEC,51C8,53A4,5641,5699,57F0,5864,5AAF,5BC0,5ED5,5F54,61DE,64E3,65C2,66CF,67FA,6BAD,6C02,6CDD,6DE9,6E88,7055,7343,7431,7E8D,7FEB,8277,846F,8518,8553,884A,8855,885A,8988,8B1A,8B6D,8B9A,8E30,933C,937C,938C,93C7,95C7,97C6,992C,9D70,9DBF,9DF4
488-489,58D-58F,5C4-5C7,606-60B,6D6-6DC,6DE-70D,710-74A,74D-7B1,7C0-7FA,7FD-82D,830-83E,840-85B,85E,860-86A,870-88E,898-8E1,8E3-900,904-93B,93D,94E-94F,958-961,966-983,985-98C,98F-990,993-9A8,9AA-9B0,9B2,9B6-9B9,9BC-9C4,9C7-9C8,9CB-9CE,9D7,9DC-9DD,9DF-9E3,9E6-9FE,A01-A03,A05-A0A,A0F-A10,A13-A28,A2A-A30,A32-A33,A35-A36,A38-A39,A3C,A3E-A42,A47-A48,A4B-A4D,A51,A59-A5C,A5E,A66-A76,A81-A83,A85-A8D,A8F-A91,A93-AA8,AAA-AB0,AB2-AB3,AB5-AB9,ABC-AC5,AC7-AC9,ACB-ACD,AD0,AE0-AE3,AE6-AF1,AF9-AFF,B01-B03,B05-B0C,B0F-B10,B13-B28,B2A-B30,B32-B33,B35-B39,B3C-B44,B47-B48,B4B-B4D,B55-B57,B5C-B5D,B5F-B63,B66-B77,B82-B83,B85-B8A,B8E-B90,B92-B95,B99-B9A,B9C,B9E-B9F,BA3-BA4,BA8-BAA,BAE-BB9,BBE-BC2,BC6-BC8,BCA-BCD,BD0,BD7,BE6-BFA,C00-C0C,C0E-C10,C12-C28,C2A-C39,C3C-C44,C46-C48,C4A-C4D,C55-C56,C58-C5A,C5D,C60-C63,C66-C6F,C77-C8C,C8E-C90,C92-CA8,CAA-CB3,CB5-CB9,CBC-CC4,CC6-CC8,CCA-CCD,CD5-CD6,CDD-CDE,CE0-CE3,CE6-CEF,CF1-CF3,D00-D0C,D0E-D10,D12-D44,D46-D48,D4A-D4F,D54-D63,D66-D7F,D81-D83,D85-D96,D9A-DB1,DB3-DBB,DBD,DC0-DC6,DCA,DCF-DD4,DD6,DD8-DDF,DE6-DEF,DF2-DF4,EB1-EBD,EC0-EC4,EC6,EC8-ECE,ED0-ED9,EDC-EDF,F00-F47,F49-F6C,F71-F97,F99-FBC,FBE-FCC,FCE-FDA,1000-109F,115F-1160,1200-1248,124A-124D,1250-1256,1258,125A-125D,1260-1288,128A-128D,1290-12B0,12B2-12B5,12B8-12BE,12C0,12C2-12C5,12C8-12D6,12D8-1310,1312-1315,1318-135A,135D-137C,1380-1399,13F8-13FD,1400-169C,1700-1715,171F-1736,1740-1753,1760-176C,176E-1770,1772-1773,1780-17DD,17E0-17E9,17F0-17F9,1800-180D,180F-1819,1820-1878,1880-18AA,18B0-18F5,1900-191E,1920-192B,1930-193B,1940,1944-196D,1970-1974,1980-19AB,19B0-19C9,19D0-19DA,19DE-1A1B,1A1E-1A5E,1A60-1A7C,1A7F-1A89,1A90-1A99,1AA0-1AAD,1AB0-1ACE,1B00-1B4C,1B50-1B7E,1B80-1BF3,1BFC-1C37,1C3B-1C49,1C4D-1C88,1C90-1CBA,1CBD-1CC7,1CD0-1CFA,1DC0-1DFF,2000-200A,202F,205F,2090-209C,20C0,2400-2426,2440-244A,2700,27BF-27F4,2800,2900-2B11,2B1B-2B4F,2B56-2B73,2B76-2B95,2B97-2CF3,2CF9-2D25,2D27,2D2D,2D30-2D67,2D6F-2D70,2D7F-2D96,2DA0-2DA6,2DA8-2DAE,2DB0-2DB6,2DB8-2DBE,2DC0-2DC6,2DC8-2DCE,2DD0-2DD6,2DD8-2DDE,2DE0-2E5D,2FF0-3000,3164,3190-319F,31C0-31E3,31EF,4DC0-4DFF,9FA6-A48C,A490-A4C6,A4D0-A62B,A640-A6F7,A700-A7CA,A7D0-A7D1,A7D3,A7D5-A7D9,A7F2-A82C,A830-A839,A840-A877,A880-A8C5,A8CE-A8D9,A8E0-A953,A95F-A97C,A980-A9CD,A9CF-A9D9,A9DE-A9FE,AA00-AA36,AA40-AA4D,AA50-AA59,AA5C-AAC2,AADB-AAF6,AB01-AB06,AB09-AB0E,AB11-AB16,AB20-AB26,AB28-AB2E,AB30-AB6B,AB70-ABED,ABF0-ABF9,D7B0-D7C6,D7CB-D7FB,F900-FA6D,FA70-FAD9,FB00-FB06,FB13-FB17,FB1D-FB36,FB38-FB3C,FB3E,FB40-FB41,FB43-FB44,FB46-FB4F,FBB2-FBC2,FBD3-FD8F,FD92-FDC7,FDCF,FDF0-FE19,FE20-FE40,FE42-FE4E,FE50-FE52,FE54-FE60,FE62-FE66,FE68-FE6B,FE70-FE74,FE76-FE7F,FFA0,FFC2-FFC7,FFCA-FFCF,FFD2-FFD7,FFDA-FFDC,FFE8-FFEE,FFFC-FFFD
E000-F8FF
3400-4DBF`;
const COLUMNS = 28, ROWS = 16, CELLS = COLUMNS * ROWS, FPS = 8;
const SIDE = 60, TOP = 41, BOTTOM = -36;               // milieu des reperes roses
const FIRST = [-56, 34], STEP = 4;
const VISIBLE = [1, 120], ABSENT = [121, 219];         // page temoin

const read = text => text.split(',').filter(Boolean).flatMap(r => {
  const [a, b = a] = r.split('-').map(x => parseInt(x, 16));
  return Array.from({ length: b - a + 1 }, (_, n) => a + n);
});
const all = UNKNOWN.split('\n').flatMap(read);
const PAGES = [read(KNOWN)];
for (let n = 0; n < all.length; n += CELLS - 1) PAGES.push(all.slice(n, n + CELLS - 1));
const hex = c => c.toString(16).toUpperCase().padStart(4, '0');
const ranges = codes => {
  const out = [];
  for (const c of [...codes].sort((a, b) => a - b)) {
    const last = out[out.length - 1];
    if (last && last[1] === c - 1) last[1] = c; else out.push([c, c]);
  }
  return out.map(([a, b]) => a === b ? hex(a) : hex(a) + '-' + hex(b)).join(',');
};

function sizeOf(video) {
  const said = spawnSync(FFMPEG, ['-hide_banner', '-i', video], { encoding: 'utf8' });
  if (said.error) throw new Error('ffmpeg introuvable : ' + said.error.message);
  const found = /Video:.*? (\d{3,5})x(\d{3,5})/.exec(said.stderr);
  if (!found) throw new Error('pas de video dans ' + video);
  const w = +found[1], h = +found[2], width = Math.min(w, 2560);
  return [width - width % 2, Math.round(h * width / w / 2) * 2];
}

async function* images(video) {
  const [w, h] = sizeOf(video), size = w * h * 3;
  const run = spawn(FFMPEG, ['-v', 'error', '-i', video, '-an', '-vf', `fps=${FPS},scale=${w}:${h}`,
    '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-'], { stdio: ['ignore', 'pipe', 'inherit'] });
  let image = Buffer.allocUnsafe(size), full = 0;
  for await (const part of run.stdout) {
    let from = 0;
    while (part.length > from) {
      const taken = part.copy(image, full, from);
      from += taken; full += taken;
      if (full === size) { yield { w, h, data: image }; full = 0; }
    }
  }
}

// Les taches roses d'un seul tenant, sur un point sur deux.
function blobs({ w, h, data }) {
  const gw = w >> 1, gh = h >> 1, pink = new Uint8Array(gw * gh), found = [];
  for (let y = 0; gh > y; y++) for (let x = 0; gw > x; x++) {
    const i = (2 * y * w + 2 * x) * 3;
    if (data[i] > 160 && data[i + 2] > 160 && 110 > data[i + 1]) pink[y * gw + x] = 1;
  }
  for (let k = 0; pink.length > k; k++) {
    if (!pink[k]) continue;
    const todo = [k], b = { n: 0, x: [gw, 0], y: [gh, 0] };
    pink[k] = 0;
    while (todo.length) {
      const at = todo.pop(), x = at % gw, y = (at - x) / gw;
      b.n++; b.x = [Math.min(b.x[0], x), Math.max(b.x[1], x)]; b.y = [Math.min(b.y[0], y), Math.max(b.y[1], y)];
      for (const [ok, next] of [[x > 0, at - 1], [gw - 1 > x, at + 1], [y > 0, at - gw], [gh - 1 > y, at + gw]]) {
        if (ok && pink[next]) { pink[next] = 0; todo.push(next); }
      }
    }
    const bw = b.x[1] - b.x[0] + 1, bh = b.y[1] - b.y[0] + 1;
    // Un carre plein : ni une ligne, ni un texte, ni un point.
    if (bw >= 5 && bh >= 4 && b.n >= 0.75 * bw * bh) found.push({ n: b.n, bw, bh, x: b.x[0] + b.x[1] + 1, y: b.y[0] + b.y[1] + 1 });
  }
  return found.sort((a, b) => b.n - a.n).slice(0, 12);
}

// Le milieu des quatre reperes roses, ou rien : meme taille, et aux coins d'un rectangle.
function marks(image) {
  const all = blobs(image), near = (a, b) => 7 > Math.abs(a - b);
  const alike = (a, b) => 5 > Math.abs(a.bw - b.bw) && 5 > Math.abs(a.bh - b.bh);
  for (const a of all) for (const b of all) {
    if (!(b.x - a.x > 300 && near(a.y, b.y) && alike(a, b))) continue;
    const c = all.find(c => c.y - a.y > 150 && near(c.x, a.x) && alike(a, c));
    const d = c && all.find(d => near(d.y, c.y) && near(d.x, b.x) && alike(a, d));
    if (!d) continue;
    const left = (a.x + c.x) / 2, right = (b.x + d.x) / 2, top = (a.y + b.y) / 2, bottom = (c.y + d.y) / 2;
    return { left, top, u: (right - left) / (2 * SIDE), v: (bottom - top) / (TOP - BOTTOM) };
  }
  return null;
}
const place = (p, x, y) => [p.left + (x + SIDE) * p.u, p.top + (TOP - y) * p.v];

// 12 bits de numero, 4 bits de controle : bleu pour 0, blanc pour 1.
function number({ w, data }, p) {
  let code = 0;
  for (let bit = 0; 16 > bit; bit++) {
    const [x, y] = place(p, (bit - 7.5) * 4, TOP).map(Math.trunc);
    let red = 0, blue = 0;
    for (let dy = -2; 2 >= dy; dy++) for (let dx = -3; 3 >= dx; dx++) {
      const i = ((y + dy) * w + x + dx) * 3;
      red += data[i] / 35; blue += data[i + 2] / 35;
    }
    if (140 > blue || (red > 90 && 160 > red)) return null;
    code = code * 2 + (red > 125 ? 1 : 0);
  }
  const page = code >> 4, sum = (page & 15) + (page >> 4 & 15) + (page >> 8 & 15) + 5;
  return (sum & 15) === (code & 15) && PAGES.length > page ? page : null;
}

const corner = (p, n) => place(p, FIRST[0] + n % COLUMNS * STEP - 0.7, FIRST[1] - Math.trunc(n / COLUMNS) * STEP + 0.6);

// Additionne les cases en gris, un peu plus larges que le texte : les accents debordent.
function addCells({ w, h, data }, p, into) {
  const cw = Math.trunc(3.9 * p.u), ch = Math.trunc(3.9 * p.v);
  if (!into || into.cw !== cw || into.ch !== ch) into = { cw, ch, p, n: 0, sum: new Float32Array(CELLS * cw * ch) };
  let k = 0;
  for (let n = 0; CELLS > n; n++) {
    const [x0, y0] = corner(p, n).map(Math.round);
    for (let y = y0; y0 + ch > y; y++) for (let x = x0; x0 + cw > x; x++, k++) {
      const i = (y * w + x) * 3;
      if (h > y && w > x) into.sum[k] += (data[i] + data[i + 1] + data[i + 2]) / 3;
    }
  }
  into.n++;
  return into;
}

// Surface qui differe de la case vide, au meilleur decalage d'un pixel.
function ink(cells, at, look, from, cw, ch) {
  let best = Infinity;
  for (let dy = -1; 1 >= dy; dy++) for (let dx = -1; 1 >= dx; dx++) {
    let value = 0;
    for (let y = 2; ch - 2 > y; y++) for (let x = 2; cw - 2 > x; x++) {
      const d = Math.abs(cells[at + y * cw + x] - look[from + (y + dy) * cw + x + dx]);
      if (d > 45) value += d;
    }
    best = Math.min(best, value / 255);
  }
  return best;
}
const median = v => { v.sort((a, b) => a - b); return v[v.length >> 1]; };

async function analyse(videos) {
  const seen = new Map();
  let lost = 0, frames = 0;
  for (const video of videos) {
    let page = null, waiting = null, held = null, count = 0;
    const close = () => {
      if (page !== null && held && (!seen.has(page) || held.n > seen.get(page).n)) seen.set(page, held);
    };
    for await (const image of images(video)) {
      frames++;
      const p = marks(image), now = p && number(image, p);
      if (now === null) { lost++; continue; }
      if (now !== page) { close(); page = now; waiting = held = null; count = 0; }
      // La premiere et la derniere image d'une page peuvent en montrer deux melees :
      // chaque image attend la suivante, et la premiere ne compte pas.
      if (waiting && 12 > (held ? held.n : 0)) held = addCells(waiting.image, waiting.p, held);
      waiting = count++ > 0 ? { image: { ...image, data: Buffer.from(image.data) }, p } : null;
      if (count === 1) held = null;
    }
    close();
  }
  if (!seen.size) throw new Error('Aucune page lue : les quatre reperes roses doivent etre entiers dans l\'image.');
  const shape = c => c.cw + 'x' + c.ch, shapes = {};
  for (const c of seen.values()) shapes[shape(c)] = (shapes[shape(c)] || 0) + 1;
  const usual = Object.keys(shapes).sort((a, b) => shapes[b] - shapes[a])[0];
  const mean = new Map();
  for (const [page, c] of seen) mean.set(page, { cw: c.cw, ch: c.ch, p: c.p, data: Uint8Array.from(c.sum, v => v / c.n + 0.5) });
  // La meme case sur toutes les pages : le plus souvent vide, et posee au meme pixel.
  const alike = [...mean].filter(([p, c]) => p > 0 && PAGES.length - 1 > p && shape(c) === usual).map(e => e[1]);
  let common = null;
  if (alike.length >= 15) {
    common = new Uint8Array(alike[0].data.length);
    for (let k = 0; common.length > k; k++) common[k] = median(alike.map(c => c.data[k]));
  }
  // A quoi ressemble un caractere absent, d'apres la page temoin.
  const first = mean.get(0);
  let missing = null;
  if (first) {
    const size = first.cw * first.ch;
    missing = new Uint8Array(size);
    for (let k = 0; size > k; k++) {
      const v = [];
      for (let n = ABSENT[0]; ABSENT[1] >= n; n++) v.push(first.data[n * size + k]);
      missing[k] = median(v);
    }
  }
  // Une case vide tombe entre deux points, pas au meme endroit d'une colonne a l'autre :
  // celles du temoin qui sont tombees le plus pres.
  const phase = (p, n) => corner(p, n).map(v => v - Math.round(v));
  const closest = (p, n, not) => {
    const [x, y] = phase(p, n), found = [];
    for (let m = ABSENT[0]; ABSENT[1] >= m; m++) {
      const [a, b] = phase(first.p, m);
      if (m !== not) found.push([Math.hypot(a - x, b - y), m]);
    }
    return found.sort((a, b) => a[0] - b[0]).slice(0, 24).map(f => f[1]);
  };
  const letters = [], results = new Map();
  for (const [page, c] of mean) {
    const size = c.cw * c.ch, values = [];
    let letter = 0;
    for (let k = 0; size > k; k++) if (c.data[k] > 45) letter += c.data[k] / 255;
    letters.push(letter);
    for (let n = 0; PAGES[page].length >= n; n++) {
      let v = ink(c.data, n * size, c.data, 0, c.cw, c.ch);
      if (v > 0 && missing && shape(c) === shape(first)) v = Math.min(v, ink(c.data, n * size, missing, 0, c.cw, c.ch));
      if (v > 0 && first && shape(c) === shape(first)) {
        // Une case du temoin ne se compare pas a elle-meme.
        for (const m of closest(c.p, n, page === 0 ? n : -1)) {
          if (0.02 * letter >= v) break;
          v = Math.min(v, ink(c.data, n * size, first.data, m * size, c.cw, c.ch));
        }
      }
      if (v > 0 && common && shape(c) === usual) v = Math.min(v, ink(c.data, n * size, common, n * size, c.cw, c.ch));
      values.push(v);
    }
    results.set(page, values);
  }
  const letter = median(letters), low = 0.03 * letter, high = 0.1 * letter;
  const visible = [], unsure = [], blank = [];
  for (const [page, values] of results) {
    if (page === 0) continue;
    PAGES[page].forEach((c, n) => (values[n + 1] >= high ? visible : values[n + 1] > low ? unsure : blank).push(c));
  }
  let witness = null;
  if (first) {
    const v = results.get(0), count = ([a, b], ok) => v.slice(a, b + 1).filter(ok).length;
    witness = {
      presents_lus: count(VISIBLE, x => x >= high), sur_presents: VISIBLE[1] - VISIBLE[0] + 1,
      absents_lus: count(ABSENT, x => low >= x), sur_absents: ABSENT[1] - ABSENT[0] + 1,
      autres_visibles: ranges(PAGES[0].filter((_, n) => n + 1 > ABSENT[1] && v[n + 1] >= high)),
    };
  }
  return {
    temoin: witness, pages_lues: seen.size, pages: PAGES.length,
    pages_manquantes: PAGES.map((_, n) => n + 1).filter(n => !seen.has(n - 1)),
    images: frames, images_sans_page: lost,
    nombre: { visible: visible.length, incertain: unsure.length, vide: blank.length },
    visible: ranges(visible), incertain: ranges(unsure), vide: ranges(blank),
  };
}

// Une petite video : un "o" dans chaque case, et un dessin a cote d'un caractere sur trois.
async function selfTest() {
  const w = 1920, h = 1080, file = path.join(os.tmpdir(), 'warden-film-essai.mp4');
  const drawn = c => 0x250 > c || (c >= 0x400 && 0x500 > c) || (!(c >= 0x13A0 && 0x1700 > c) && (c * 7919 >> 5) % 3 === 0);
  const run = spawn(FFMPEG, ['-v', 'error', '-y', '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-s', `${w}x${h}`, '-r', '1', '-i', '-',
    '-r', '10', '-c:v', 'mpeg4', '-q:v', '4', '-pix_fmt', 'yuv420p', file], { stdio: ['pipe', 'inherit', 'inherit'] });
  const p = { left: 60, top: 78.75, u: 15, v: 11.25 };
  for (let page = 0; PAGES.length > page; page++) {
    const data = Buffer.alloc(w * h * 3);
    const box = (x, y, bw, bh, colour) => {
      for (let b = Math.round(y); Math.round(y) + bh > b; b++) for (let a = Math.round(x); Math.round(x) + bw > a; a++) data.set(colour, (b * w + a) * 3);
    };
    for (const x of [-SIDE, SIDE]) for (const y of [TOP, BOTTOM]) { const [a, b] = place(p, x, y); box(a - 18, b - 13, 36, 27, [255, 0, 255]); }
    const code = page * 16 + ((page & 15) + (page >> 4 & 15) + (page >> 8 & 15) + 5 & 15);
    for (let bit = 0; 16 > bit; bit++) {
      const [a, b] = place(p, (bit - 7.5) * 4, TOP);
      box(a - 25, b - 13, 51, 27, code >> (15 - bit) & 1 ? [255, 255, 255] : [0, 0, 255]);
    }
    for (let n = 0; PAGES[page].length >= n; n++) {
      const [x, y] = place(p, FIRST[0] + n % COLUMNS * STEP, FIRST[1] - Math.trunc(n / COLUMNS) * STEP);
      box(x, y + 10, 10, 12, [255, 255, 255]); box(x + 2, y + 12, 6, 8, [0, 0, 0]);
      const c = PAGES[page][n - 1];
      if (n > 0 && drawn(c)) { box(x + 14 + c % 5, y + 4 + c % 7, 3 + c % 11, 3, [255, 255, 255]); box(x + 16, y + 10 + c % 3, 2, 9, [255, 255, 255]); }
    }
    if (!run.stdin.write(data)) await new Promise(ok => run.stdin.once('drain', ok));
  }
  run.stdin.end();
  await new Promise(ok => run.once('close', ok));
  const found = await analyse([file]);
  fs.unlinkSync(file);
  const visible = new Set(read(found.visible)), wrong = all.filter(c => visible.has(c) !== drawn(c));
  console.log(`${found.pages_lues} pages sur ${PAGES.length}, ${wrong.length} erreurs sur ${all.length} caracteres`);
  if (wrong.length) console.log('faux : ' + ranges(wrong));
  if (wrong.length || found.pages_manquantes.length) process.exitCode = 1; else console.log('ESSAI OK');
}

module.exports = { analyse, PAGES };
if (require.main === module) {
  const args = process.argv.slice(2);
  const go = args[0] === '--essai' ? selfTest() : 2 > args.length
    ? Promise.reject(new Error('node lire.js video.mp4 sortie.json, ou node lire.js --essai'))
    : analyse(args.slice(0, -1)).then(found => {
      fs.writeFileSync(args[args.length - 1], JSON.stringify(found, null, 1));
      const { visible, incertain, vide, ...summary } = found;
      console.log(JSON.stringify(summary, null, 1));
    });
  go.catch(e => { console.error(e.message); process.exitCode = 1; });
}
