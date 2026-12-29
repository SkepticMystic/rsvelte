// addon.mjs <addon> <units dir> <rounds> [api dir]
import fs from 'node:fs'; import path from 'node:path'; import { pathToFileURL } from 'node:url';
const [addon, dir, rounds = '9', api = path.resolve('apps/rsvelte')] = process.argv.slice(2);
process.env.RSVELTE_BINDING = addon;
const { compiler } = await import(pathToFileURL(path.join(api, 'compiler-api.js')).href);
const binding = (await import(pathToFileURL(path.join(api, 'binding.js')).href)).default;
const { sourceMap } = await import(pathToFileURL(path.join(api, 'source-map.js')).href);
const c = compiler(binding, binding.VERSION);
const files = fs.readdirSync(dir).sort().map(d => [path.join('/app/src', d), fs.readFileSync(path.join(dir, d, 'input.svelte'), 'utf8')]);
const root = '/app';
const ok = files.filter(([f, s]) => { try { c.compile(s, { filename: f, rootDir: root }); c.parse(s, { modern: true }); return true; } catch { return false; } });
const maps = ok.map(([f, s]) => binding.compile(s, f, root, 'client', false, false, false, undefined)[1]);
const outs = ok.map(([f, s]) => binding.parse(s, false, 0, 0));
let sink = 0;
const arms = {
  'compile client (package)': () => { for (const [f, s] of ok) sink += c.compile(s, { filename: f, rootDir: root, generate: 'client' }).js.code.length; },
  'compile client (binding only)': () => { for (const [f, s] of ok) sink += binding.compile(s, f, root, 'client', false, false, false, undefined)[0].length; },
  'JSON.parse of maps': () => { for (const m of maps) sink += JSON.parse(m).mappings.length; },
  'sourceMap() of maps': () => { for (let i = 0; i < ok.length; i++) sink += sourceMap(maps[i], ok[i][1], undefined).mappings.length; },
  'compile server (package)': () => { for (const [f, s] of ok) sink += c.compile(s, { filename: f, rootDir: root, generate: 'server' }).js.code.length; },
  'client then server (package)': () => { for (const [f, s] of ok) { sink += c.compile(s, { filename: f, rootDir: root, generate: 'client' }).js.code.length; sink += c.compile(s, { filename: f, rootDir: root, generate: 'server' }).js.code.length; } },
  'client all, then server all': () => { for (const g of ['client', 'server']) for (const [f, s] of ok) sink += c.compile(s, { filename: f, rootDir: root, generate: g }).js.code.length; },
  'parse (package)': () => { for (const [f, s] of ok) sink += Object.keys(c.parse(s, { modern: true })).length; },
  'parse (binding only)': () => { for (const [f, s] of ok) sink += binding.parse(s, false, 1, 0).tokens.length; },
};
const t = Object.fromEntries(Object.keys(arms).map(k => [k, []]));
for (let r = 0; r <= +rounds; r++) for (const [k, f] of Object.entries(arms)) { const cpu = () => { const u = process.threadCpuUsage(); return (u.user + u.system) / 1000; }; const s = cpu(); f(); const e = cpu() - s; if (r) t[k].push(e); }
console.log(`${ok.length} of ${files.length} components, ${rounds} rounds, ms`);
for (const [k, v] of Object.entries(t)) { v.sort((a, b) => a - b); console.log(k.padEnd(34), 'median', v[v.length >> 1].toFixed(1).padStart(8), ' min', v[0].toFixed(1).padStart(8)); }
