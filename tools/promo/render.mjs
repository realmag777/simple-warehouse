// Renders the tutorial picture frame by frame in headless Edge (stage.html,
// a pure function of time) and pipes the frames into ffmpeg. No window.
//
//   node tools/promo/render.mjs                 -> run/promo/picture.mp4
//   node tools/promo/render.mjs --at 3,12.5     -> run/promo/check/at-<t>.png (single frames to look at)
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { spawn } from 'node:child_process';
import { launch } from '../e2e/cdp.mjs';

const root = new URL('../../', import.meta.url).pathname.replace(/^\/(\w:)/, '$1');
const promo = root + 'run/promo/';
const FF = process.env.FF || 'D:/projects/_claude/claude-bear-promo-video/.work/tools/ffmpeg-9.0.2-essentials_build/bin/ffmpeg.exe';
const FPS = 30;
const tl = JSON.parse(readFileSync(promo + 'timeline.json', 'utf8'));
// The music may make the video a little longer than the timeline: the end card holds.
const total = Number(process.env.TOTAL || tl.total);
copyFileSync(root + 'crates/warehouse/ui/icon.svg', promo + 'icon.svg');

const at = process.argv.includes('--at') ? process.argv[process.argv.indexOf('--at') + 1].split(',').map(Number) : null;
const page = await launch({ width: 1920, height: 1080, port: 9354 });
try {
  await page.goto('file:///' + root + 'tools/promo/stage.html');
  await page.eval(`init(${JSON.stringify(tl)}, ${JSON.stringify('file:///' + promo)})`);
  if (at) {
    mkdirSync(promo + 'check', { recursive: true });
    for (const t of at) {
      await page.eval(`draw(${t})`);
      await page.shot(promo + `check/at-${t.toFixed(2)}.png`);
    }
    console.log('frames in run/promo/check');
  } else {
    const n = Math.round(total * FPS);
    const ff = spawn(FF, ['-v', 'error', '-y', '-f', 'image2pipe', '-framerate', String(FPS), '-c:v', 'mjpeg', '-i', '-',
      '-c:v', 'libx264', '-preset', 'slow', '-crf', '16', '-pix_fmt', 'yuv420p', '-r', String(FPS), promo + 'picture.mp4'], { stdio: ['pipe', 'inherit', 'inherit'] });
    const started = Date.now();
    for (let i = 0; i < n; i++) {
      await page.eval(`draw(${(i / FPS).toFixed(4)})`);
      const res = await page.send('Page.captureScreenshot', { format: 'jpeg', quality: 95 });
      const buf = Buffer.from(res.data, 'base64');
      if (!ff.stdin.write(buf)) await new Promise((r) => ff.stdin.once('drain', r));
      if (i % 300 === 0) console.log(`frame ${i}/${n} (${((Date.now() - started) / 1000).toFixed(0)} s)`);
    }
    ff.stdin.end();
    await new Promise((r) => ff.on('close', r));
    console.log(`picture.mp4: ${n} frames, ${total.toFixed(2)} s, ${((Date.now() - started) / 1000).toFixed(0)} s to render`);
  }
  if (page.consoleErrors.length) console.log('console errors:', page.consoleErrors.join(' | '));
} finally {
  await page.close();
}
