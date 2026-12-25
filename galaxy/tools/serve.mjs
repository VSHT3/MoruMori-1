// A tiny static server for the page: node tools/serve.mjs [port 5174]

import { createReadStream, realpathSync } from 'node:fs';
import { realpath, stat } from 'node:fs/promises';
import { createServer } from 'node:http';
import { extname, join, resolve, sep } from 'node:path';
import { pipeline } from 'node:stream/promises';
import { fileURLToPath } from 'node:url';

export const ROOT = realpathSync(fileURLToPath(new URL('..', import.meta.url)));

const TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.txt': 'text/plain; charset=utf-8',
  '.wasm': 'application/wasm',
  '.woff2': 'font/woff2',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.webp': 'image/webp',
  '.ico': 'image/x-icon',
  '.mp4': 'video/mp4',
};

const isInside = (path) => path === ROOT || path.startsWith(ROOT + sep);

function refuse(response, status, text) {
  response.writeHead(status, { 'Content-Type': 'text/plain; charset=utf-8', 'Cache-Control': 'no-store' });
  response.end(`${text}\n`);
}

/** The real file behind a request path, or an HTTP status when there is none to give. */
async function locate(url) {
  let path;
  try {
    path = decodeURIComponent(new URL(url, 'http://localhost').pathname);
  } catch {
    return 400;
  }
  if (path.includes('\0')) return 400;
  let file = resolve(ROOT, `.${path}`);
  if (!isInside(file)) return 403;
  try {
    if ((await stat(file)).isDirectory()) file = join(file, 'index.html');
    // A link inside the root may still point out of it.
    file = await realpath(file);
    if (!isInside(file)) return 403;
    const info = await stat(file);
    return info.isFile() ? { file, size: info.size } : 404;
  } catch {
    return 404;
  }
}

export async function serveFile(request, response) {
  if (request.method !== 'GET' && request.method !== 'HEAD') {
    response.setHeader('Allow', 'GET, HEAD');
    return refuse(response, 405, 'Only GET and HEAD are served here.');
  }
  const found = await locate(request.url);
  if (found === 400) return refuse(response, 400, 'This address cannot be read.');
  if (found === 403) return refuse(response, 403, 'This path is outside the served folder.');
  if (found === 404) return refuse(response, 404, `Not found: ${request.url}`);
  response.writeHead(200, {
    'Content-Type': TYPES[extname(found.file).toLowerCase()] ?? 'application/octet-stream',
    'Content-Length': found.size,
    'Cache-Control': 'no-store',
    'X-Content-Type-Options': 'nosniff',
  });
  if (request.method === 'HEAD') return response.end();
  // The browser may close the connection half way; that is its right.
  await pipeline(createReadStream(found.file), response).catch(() => response.destroy());
}

/** Listens on this computer only. Port 0 takes any free one. */
export function listen(port, handler = serveFile) {
  const server = createServer(handler);
  return new Promise((done, fail) => {
    server.once('error', fail);
    server.listen(port, '127.0.0.1', () => done(server));
  });
}

if (process.argv[1] && realpathSync(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const port = Number(process.argv[2] ?? 5174);
  if (!Number.isInteger(port) || port < 0 || port > 65535) {
    console.error('Usage: node tools/serve.mjs [port 5174]');
    process.exit(1);
  }
  try {
    const server = await listen(port);
    console.log(`http://localhost:${server.address().port}/`);
  } catch (error) {
    console.error(error.code === 'EADDRINUSE' ? `Port ${port} is already in use.` : error.message);
    process.exit(1);
  }
}
