// Collects the game and the Steam library into dist-steam/ for upload to Steam.
import { copyFileSync, mkdirSync, readdirSync, existsSync, statSync } from 'node:fs';
import { join } from 'node:path';

const release = 'src-tauri/target/release';
const [exe, lib] = {
  win32: ['driftbound.exe', 'steam_api64.dll'],
  linux: ['driftbound', 'libsteam_api.so'],
  darwin: ['driftbound', 'libsteam_api.dylib'],
}[process.platform];

const found = readdirSync(join(release, 'build'))
  .filter((d) => d.startsWith('steamworks-sys-'))
  .map((d) => join(release, 'build', d, 'out', lib))
  .filter(existsSync)
  .sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs)[0];
if (!found) throw new Error(`${lib} not found. Did the release build finish?`);

mkdirSync('dist-steam', { recursive: true });
copyFileSync(join(release, exe), join('dist-steam', exe));
copyFileSync(found, join('dist-steam', lib));
console.log(`Ready: dist-steam/${exe} and dist-steam/${lib}`);
