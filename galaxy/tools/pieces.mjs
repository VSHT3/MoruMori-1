// Large network files for the page's host, which takes no file over 25 MiB
// (Cloudflare's static assets): beside <id>.nnue lie <id>.nnue.1, <id>.nnue.2
// and so on, and `npm run deploy` leaves the whole one at home.

const PIECE = 24 * 2 ** 20;

/** How many pieces a file of so many bytes is sent in; 0 if it goes whole. */
export const piecesOf = (bytes) => (bytes > PIECE ? Math.ceil(bytes / PIECE) : 0);

/** The pieces of `data`, in order; none if it goes whole. */
export const cut = (data) => Array.from({ length: piecesOf(data.length) }, (_, i) => data.subarray(i * PIECE, (i + 1) * PIECE));
