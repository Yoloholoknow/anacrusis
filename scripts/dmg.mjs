// Wraps the built Anacrusis.app in a disk image: open it, drag the app onto
// Applications. Build the app first (`npm run app:build`); this reuses it.
import { execFileSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const root = resolve(import.meta.dirname, '..');
const conf = JSON.parse(readFileSync(join(root, 'src-tauri', 'tauri.conf.json'), 'utf8'));
const metadata = execFileSync('cargo', ['metadata', '--format-version', '1', '--no-deps'], { cwd: root, maxBuffer: 64 << 20 });
const target = JSON.parse(metadata).target_directory;
const app = join(target, 'release', 'bundle', 'macos', `${conf.productName}.app`);
if (!existsSync(app)) throw new Error(`No ${app}. Run \`npm run app:build\` first.`);

const stage = mkdtempSync(join(tmpdir(), 'anacrusis-dmg-'));
const out = join(target, 'release', 'bundle', 'dmg');
const dmg = join(out, `${conf.productName}_${conf.version}_aarch64.dmg`);
try {
  cpSync(app, join(stage, `${conf.productName}.app`), { recursive: true, verbatimSymlinks: true });
  symlinkSync('/Applications', join(stage, 'Applications'));
  mkdirSync(out, { recursive: true });
  rmSync(dmg, { force: true });
  execFileSync('hdiutil', ['create', '-volname', conf.productName, '-srcfolder', stage, '-format', 'UDZO', '-ov', dmg], { stdio: 'inherit' });
  execFileSync('hdiutil', ['verify', dmg], { stdio: 'inherit' });
  console.log(`\nDisk image: ${dmg}`);
} finally {
  rmSync(stage, { recursive: true, force: true });
}
