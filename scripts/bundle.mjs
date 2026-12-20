// Builds and ad-hoc signs target/release/bundle/macos/Anacrusis.app (arm64).
//
// The same steps `tauri build --bundles app` takes, without the Tauri CLI, whose
// file watcher cannot start in a sandbox. Everything is read from
// tauri.conf.json, so `npm run app:build:tauri` produces an equivalent bundle.
import { execFileSync } from 'node:child_process';
import { chmodSync, copyFileSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

const root = resolve(import.meta.dirname, '..');
const tauriDir = join(root, 'src-tauri');
const conf = JSON.parse(readFileSync(join(tauriDir, 'tauri.conf.json'), 'utf8'));
const { minimumSystemVersion, signingIdentity } = conf.bundle.macOS;
const EXECUTABLE = 'anacrusis';

if (process.platform !== 'darwin' || process.arch !== 'arm64') {
  throw new Error('Anacrusis.app is built on an Apple Silicon Mac (arm64 Node) only.');
}

const run = (command, args, env = {}) =>
  execFileSync(command, args, { cwd: root, stdio: 'inherit', env: { ...process.env, ...env } });

// Cargo knows where it writes (CARGO_TARGET_DIR, .cargo/config.toml).
const metadata = execFileSync('cargo', ['metadata', '--format-version', '1', '--no-deps'], { cwd: root, maxBuffer: 64 << 20 });
const target = JSON.parse(metadata).target_directory;

try {
  // 1. The web UI, without the sample-data backend.
  run('npm', ['run', 'build'], { TAURI_ENV_PLATFORM: 'darwin' });
  const assets = join(root, 'dist', 'assets');
  const sampleData = readdirSync(assets).some((name) => readFileSync(join(assets, name), 'utf8').includes('Paper Lanterns'));
  if (sampleData) throw new Error('The app build still contains sample data.');

  // 2. The binary, with the UI embedded (custom-protocol is what `tauri build` adds).
  run('cargo', ['build', '--release', '-p', EXECUTABLE, '--features', 'tauri/custom-protocol'], {
    MACOSX_DEPLOYMENT_TARGET: minimumSystemVersion,
  });

  // 3. The bundle.
  const app = join(target, 'release', 'bundle', 'macos', `${conf.productName}.app`);
  const contents = join(app, 'Contents');
  rmSync(app, { recursive: true, force: true });
  mkdirSync(join(contents, 'MacOS'), { recursive: true });
  mkdirSync(join(contents, 'Resources'));
  copyFileSync(join(target, 'release', EXECUTABLE), join(contents, 'MacOS', EXECUTABLE));
  chmodSync(join(contents, 'MacOS', EXECUTABLE), 0o755);
  copyFileSync(join(tauriDir, 'icons', 'icon.icns'), join(contents, 'Resources', 'icon.icns'));

  // No ATS exceptions or entitlements: the web view only loads the embedded UI and
  // https images, and all other networking is Rust, which ATS does not cover.
  const info = {
    CFBundleDevelopmentRegion: 'en',
    CFBundleDisplayName: conf.productName,
    CFBundleExecutable: EXECUTABLE,
    CFBundleIconFile: 'icon.icns',
    CFBundleIdentifier: conf.identifier,
    CFBundleInfoDictionaryVersion: '6.0',
    CFBundleName: conf.productName,
    CFBundlePackageType: 'APPL',
    CFBundleShortVersionString: conf.version,
    CFBundleVersion: conf.version,
    LSApplicationCategoryType: `public.app-category.${conf.bundle.category.toLowerCase()}`,
    LSMinimumSystemVersion: minimumSystemVersion,
    NSHighResolutionCapable: true,
  };
  const entry = ([key, value]) =>
    `  <key>${key}</key>\n  ${value === true ? '<true/>' : `<string>${value}</string>`}`;
  writeFileSync(
    join(contents, 'Info.plist'),
    `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
${Object.entries(info).map(entry).join('\n')}
</dict>
</plist>
`,
  );

  run('codesign', ['--force', '--sign', signingIdentity, app]);
  run('codesign', ['--verify', '--deep', '--strict', app]);
  console.log(`\nSigned ${app}`);

  // `--install`: put it where Spotlight and Launchpad look.
  if (process.argv.includes('--install')) {
    const installed = join('/Applications', `${conf.productName}.app`);
    rmSync(installed, { recursive: true, force: true });
    run('ditto', [app, installed]);
    console.log(`Installed ${installed}`);
  }
} finally {
  // Leave dist/ as the browser build again, even after a failure, for the e2e suites.
  run('npm', ['run', 'build']);
}
