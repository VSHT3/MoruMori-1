// Renders the film, frame by frame, with its sound:
//
//   node tools/film.mjs --size 3840x2160 --fps 60 --samples 16 --from 0 --to end --out film/morumori-galaxy.mp4
//   node tools/film.mjs --still 1500 [--size 1920x1080] [--samples 16] [--out film/still-01500.png]
//
// --from and --to are frames, or seconds when written like 12.5s; --to is not
// included. Needs ffmpeg and playwright's chromium (npx playwright install chromium).

import { spawn } from 'node:child_process';
import { mkdir, writeFile } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { chromium } from 'playwright';
import { ROOT, listen, serveFile } from './serve.mjs';

const FRAME = '/__film/frame';
const SOUND = '/__film/sound';

function fail(message) {
  console.error(message);
  process.exit(1);
}

function readOptions() {
  let values;
  try {
    ({ values } = parseArgs({
      options: {
        size: { type: 'string', default: '3840x2160' },
        fps: { type: 'string', default: '60' },
        samples: { type: 'string', default: '16' },
        from: { type: 'string', default: '0' },
        to: { type: 'string', default: 'end' },
        out: { type: 'string' },
        still: { type: 'string' },
      },
    }));
  } catch (error) {
    fail(error.message);
  }
  const whole = (name, least) => {
    const n = Number(values[name]);
    if (!Number.isInteger(n) || n < least) fail(`--${name} must be a whole number from ${least}.`);
    return n;
  };
  const [, width, height] = (/^(\d+)x(\d+)$/.exec(values.size) ?? []).map(Number);
  if (!width || !height) fail('--size must look like 3840x2160.');
  if (values.still === undefined && (width % 2 || height % 2)) fail('Both sides of --size must be even for a video.');
  const moment = (name) => {
    const text = values[name];
    if (name === 'to' && text === 'end') return null;
    const [, number, unit] = /^(\d+(?:\.\d+)?)(s?)$/.exec(text) ?? [];
    if (number === undefined || (!unit && !Number.isInteger(Number(number)))) {
      fail(`--${name} must be a frame such as 90 or a time such as 1.5s.`);
    }
    return { value: Number(number), seconds: unit === 's' };
  };
  const still = values.still === undefined ? null : whole('still', 0);
  const name = still === null ? 'morumori-galaxy.mp4' : `still-${String(still).padStart(5, '0')}.png`;
  return {
    width,
    height,
    fps: whole('fps', 1),
    samples: whole('samples', 1),
    from: moment('from'),
    to: moment('to'),
    still,
    out: values.out ? resolve(values.out) : join(ROOT, 'film', name),
  };
}

/** Starts ffmpeg; `done` resolves when it ended well and rejects with its own words when not. */
function startFfmpeg(args) {
  const child = spawn('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-y', ...args], {
    stdio: ['pipe', 'inherit', 'pipe'],
  });
  let words = '';
  child.stderr.on('data', (chunk) => (words += chunk));
  // A broken pipe is reported by `done`, with the reason.
  child.stdin.on('error', () => {});
  const done = new Promise((finish, reject) => {
    child.once('error', (error) =>
      reject(new Error(error.code === 'ENOENT' ? 'ffmpeg is not installed.' : error.message)),
    );
    child.once('close', (code) =>
      code === 0 ? finish() : reject(new Error(`ffmpeg stopped with code ${code}.\n${words}`)),
    );
  });
  done.catch(() => {});
  return { child, done };
}

function videoArguments({ width, height, fps, out }, sound, start, seconds) {
  return [
    // Raw pictures arrive bottom row first, as WebGL keeps them.
    '-f', 'rawvideo', '-pix_fmt', 'rgba', '-video_size', `${width}x${height}`, '-framerate', String(fps), '-i', 'pipe:0',
    '-ss', start.toFixed(6), '-t', seconds.toFixed(6), '-i', sound,
    '-map', '0:v', '-map', '1:a',
    '-vf', 'vflip,scale=in_range=pc:out_range=tv:out_color_matrix=bt709:flags=lanczos+accurate_rnd+full_chroma_int,format=yuv420p',
    // aq-mode 3 gives the dark parts more bits, where bands would show first.
    '-c:v', 'libx264', '-crf', '14', '-preset', 'slow', '-x264-params', 'aq-mode=3',
    '-colorspace', 'bt709', '-color_primaries', 'bt709', '-color_trc', 'bt709', '-color_range', 'tv',
    '-c:a', 'aac', '-b:a', '320k',
    '-movflags', '+faststart', out,
  ];
}

const stillArguments = ({ width, height, out }) => [
  '-f', 'rawvideo', '-pix_fmt', 'rgba', '-video_size', `${width}x${height}`, '-i', 'pipe:0',
  '-vf', 'vflip', '-frames:v', '1', '-update', '1', '-pix_fmt', 'rgb24', out,
];

/** Resolves when ffmpeg takes more pictures; rejects with its reason when it stopped. */
async function drained({ child: { stdin }, done }) {
  if (!stdin.destroyed) {
    await new Promise((go) => {
      const over = () => {
        stdin.off('drain', over).off('close', over);
        go();
      };
      stdin.on('drain', over).on('close', over);
    });
  }
  if (stdin.destroyed) await done;
}

async function readBody(request) {
  const chunks = [];
  for await (const chunk of request) chunks.push(chunk);
  return Buffer.concat(chunks);
}

const clock = (seconds) => {
  const s = Math.max(0, Math.round(seconds));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
};

async function main() {
  const options = readOptions();
  const { width, height, samples, still, out } = options;
  const frameBytes = 4 * width * height;
  await mkdir(dirname(out), { recursive: true });

  // The page sends its pictures to this server: far faster than through the
  // browser's remote control, and byte for byte.
  let ffmpeg = null;
  let soundtrack = null;
  const server = await listen(0, async (request, response) => {
    if (request.method !== 'POST') return serveFile(request, response);
    try {
      if (request.url === SOUND) {
        soundtrack = await readBody(request);
      } else if (request.url === FRAME) {
        let size = 0;
        for await (const chunk of request) {
          size += chunk.length;
          if (!ffmpeg.child.stdin.write(chunk)) await drained(ffmpeg);
        }
        if (size !== frameBytes) throw new Error(`A frame arrived with ${size} bytes instead of ${frameBytes}.`);
      } else {
        response.writeHead(404).end();
        return;
      }
      response.writeHead(204).end();
    } catch (error) {
      response.writeHead(500, { 'Content-Type': 'text/plain; charset=utf-8' }).end(error.message);
    }
  });

  let browser;
  try {
    browser = await chromium.launch({
      channel: 'chromium', // the full browser without a window; the small headless one has no graphics card
      args: [`--use-angle=${process.platform === 'darwin' ? 'metal' : 'vulkan'}`, ...(process.platform === 'linux' ? ['--enable-features=Vulkan'] : []), '--enable-gpu', '--js-flags=--expose-gc', '--ignore-gpu-blocklist'],
    });
    const page = await browser.newPage({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1 });
    let trouble = '';
    page.on('pageerror', (error) => (trouble ||= error.stack ?? String(error)));
    page.on('console', (message) => {
      if (message.type() === 'error') console.error(`page: ${message.text()}`);
    });
    await page.goto(`http://127.0.0.1:${server.address().port}/?film`);
    await page
      .waitForFunction(() => window.film !== undefined, null, { timeout: 30_000 })
      .catch(() => {
        throw new Error(`The page did not offer window.film.\n${trouble}`);
      });

    const film = await page.evaluate(
      async ({ width, height }) => {
        await window.film.ready;
        const { gl } = window.app.galaxy;
        const info = gl.getExtension('WEBGL_debug_renderer_info');
        const renderer = gl.getParameter(info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER);
        window.film.setSize(width, height);
        return {
          renderer,
          duration: window.film.duration,
          fps: window.film.fps,
          width: gl.drawingBufferWidth,
          height: gl.drawingBufferHeight,
        };
      },
      { width, height },
    );
    if (/swiftshader|llvmpipe|softpipe|software|basic render/i.test(film.renderer)) {
      throw new Error(`The browser draws without the graphics card (${film.renderer}).`);
    }
    if (film.width !== width || film.height !== height) {
      throw new Error(`The picture is ${film.width}x${film.height}, not ${width}x${height}.`);
    }
    console.log(film.renderer);

    // Draws one frame, reads it before the browser may clear it, and hands it
    // over. The next frame is drawn while this one is still on its way.
    await page.evaluate((address) => {
      const { gl } = window.app.galaxy;
      const pixels = new Uint8Array(4 * gl.drawingBufferWidth * gl.drawingBufferHeight);
      let sending = Promise.resolve();
      window.shoot = async (n, samples) => {
        await window.film.frame(n, samples);
        gl.bindFramebuffer(gl.FRAMEBUFFER, null);
        gl.bindBuffer(gl.PIXEL_PACK_BUFFER, null);
        gl.readPixels(0, 0, gl.drawingBufferWidth, gl.drawingBufferHeight, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
        if (gl.isContextLost()) throw new Error('The graphics card was lost.');
        const picture = new Blob([pixels]);
        await sending;
        // The browser keeps sent pictures until it tidies up, and runs out of room.
        if (n % 6 === 0) gc();
        sending = fetch(address, { method: 'POST', body: picture }).then(async (answer) => {
          if (!answer.ok) throw new Error(await answer.text());
        });
        sending.catch(() => {});
      };
      window.allSent = () => sending;
    }, FRAME);
    const shoot = (n) => page.evaluate(([n, samples]) => window.shoot(n, samples), [n, samples]);
    const allSent = () => page.evaluate(() => window.allSent());
    const finish = async () => {
      await allSent();
      ffmpeg.child.stdin.end();
      await ffmpeg.done;
      if (trouble) throw new Error(trouble);
    };

    const count = Math.round(film.duration * film.fps);
    if (still !== null) {
      if (still >= count) throw new Error(`The film has frames 0 to ${count - 1}.`);
      ffmpeg = startFfmpeg(stillArguments(options));
      await shoot(still);
      await finish();
      console.log(out);
      return;
    }

    const step = film.fps / options.fps;
    if (!Number.isInteger(step)) throw new Error(`--fps must divide ${film.fps}.`);
    const frameOf = ({ value, seconds }) => (seconds ? Math.round(value * film.fps) : value);
    const from = frameOf(options.from);
    const to = options.to ? Math.min(count, frameOf(options.to)) : count;
    if (from >= to) throw new Error(`There is nothing between frame ${from} and frame ${to}.`);

    console.log('Rendering the sound');
    await page.evaluate(async (address) => {
      const answer = await fetch(address, { method: 'POST', body: await window.film.soundtrack() });
      if (!answer.ok) throw new Error(await answer.text());
    }, SOUND);
    const soundFile = join(dirname(out), 'soundtrack.wav');
    await writeFile(soundFile, soundtrack);
    soundtrack = null;

    const total = Math.ceil((to - from) / step);
    ffmpeg = startFfmpeg(videoArguments(options, soundFile, from / film.fps, total / options.fps));
    const started = performance.now();
    for (let i = 0; i < total; i++) {
      await shoot(from + i * step);
      const speed = (i + 1) / ((performance.now() - started) / 1000);
      const line = `frame ${i + 1} of ${total}, ${speed.toFixed(2)} frames per second, ${clock((total - i - 1) / speed)} left`;
      if (process.stdout.isTTY) process.stdout.write(`\r${line}\x1b[K`);
      else if (i % 60 === 0 || i === total - 1) console.log(line);
    }
    if (process.stdout.isTTY) process.stdout.write('\n');
    await finish();
    console.log(`${out}\n${soundFile}`);
  } finally {
    ffmpeg?.child.kill();
    await browser?.close();
    server.closeAllConnections();
    server.close();
  }
}

main().catch((error) => fail(error.stack ?? String(error)));
