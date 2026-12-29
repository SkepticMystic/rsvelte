// addon1.mjs <addon> <units dir> <rounds> <mode>
import fs from 'node:fs'; import path from 'node:path'; import { createRequire } from 'node:module';
const [addon, dir, rounds, mode='client'] = process.argv.slice(2);
const binding = createRequire(import.meta.url)(addon);
const files = fs.readdirSync(dir).sort().map(d => [path.join('/app/src', d), fs.readFileSync(path.join(dir, d, 'input.svelte'), 'utf8')]);
let sink = 0; const t=[];
const cpu = () => { const u = process.threadCpuUsage(); return (u.user + u.system) / 1000; };
for (let r = 0; r < +rounds; r++) { const a=cpu(); for (const [f, s] of files) sink += mode==='parse' ? (binding.parse(s,false,1,0).first|0) : binding.compile(s, f, '/app', mode, false, false, false, undefined)[0].length; t.push(cpu()-a); }
t.sort((a,b)=>a-b); console.log(mode, 'median', t[t.length>>1].toFixed(1), 'min', t[0].toFixed(1));
