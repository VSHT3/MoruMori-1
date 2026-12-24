// Evaluates record files with several networks of format 3 at once (docs/netformat.md), of any width and king-bucket
// layout, with or without threat rows and pawn pairs. For labels only: the engine is built for one shape, and here
// networks of different shapes answer for the same rows. Used through nets.py, which compiles it.
//
// Rows come in blocks. What is on the board, who attacks whom and which pawns stand together is worked out once per row
// and holds for every network (src/threats.rs and src/pawn_pairs.rs have the numbering); then one network after the
// other goes through the block, so that its weights stay in the cache.
//
// Two ends: `exact` repeats the engine's integer arithmetic to the centipawn (that is what test_council.py compares with the
// engine's `eval`); without it the layers after the first are computed in floats from the same whole numbers, as the
// trainer has them, which leaves out the rounding.
#include <pthread.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef uint64_t U64;
enum { RECORD = 32, HEADS = 8, L2 = 32, THREATS = 59808, PAIRS = 1488, WIDEST = 2048, BLOCK = 2048 };

// ---- the board ----

static U64 REACH[6][64];      // empty board, the view's orientation: own pawn, opponent's pawn, knight, bishop, rook, queen
static int BEFORE[6][64];     // how many slots of that kind lie before this square's
static int PAIR_BASE[10][10]; // first row of (attacker, target) as the view sees them, -1 where the pair does not count
static int16_t PAWNS[64][64]; // 4 x the number of a pair of pawn squares, lower square first, -1 where they are no pair
static const int STEP[8][2] = {{0, 1}, {1, 0}, {0, -1}, {-1, 0}, {1, 1}, {1, -1}, {-1, -1}, {-1, 1}}; // four straight, four diagonal
static const int LEAP[8][2] = {{1, 2}, {2, 1}, {2, -1}, {1, -2}, {-1, -2}, {-2, -1}, {-2, 1}, {-1, 2}};

static U64 slide(int sq, int from, int to, U64 occ) {
    U64 out = 0;
    for (int d = from; d < to; d++)
        for (int f = (sq & 7) + STEP[d][0], r = (sq >> 3) + STEP[d][1]; f >= 0 && f < 8 && r >= 0 && r < 8; f += STEP[d][0], r += STEP[d][1]) {
            U64 b = 1ull << (r * 8 + f);
            out |= b;
            if (occ & b) break;
        }
    return out;
}

static U64 leap(int sq) {
    U64 out = 0;
    for (int d = 0; d < 8; d++) {
        int f = (sq & 7) + LEAP[d][0], r = (sq >> 3) + LEAP[d][1];
        if (f >= 0 && f < 8 && r >= 0 && r < 8) out |= 1ull << (r * 8 + f);
    }
    return out;
}

static U64 pawn(int sq, int black) {
    U64 out = 0;
    int r = (sq >> 3) + (black ? -1 : 1);
    if (r < 0 || r > 7) return 0;
    if (sq & 7) out |= 1ull << (r * 8 + (sq & 7) - 1);
    if ((sq & 7) < 7) out |= 1ull << (r * 8 + (sq & 7) + 1);
    return out;
}

static int kind(int attacker) { return attacker % 5 ? attacker % 5 + 1 : attacker / 5; }

static void tables(void) {
    static const int TARGETS[5] = {1 << 1 | 1 << 3, 31, 15, 15, 31}; // pawn, knight, bishop, rook, queen -> types that count
    for (int s = 0; s < 64; s++) {
        int inside = s >= 8 && s < 56;
        REACH[0][s] = inside ? pawn(s, 0) : 0;
        REACH[1][s] = inside ? pawn(s, 1) : 0;
        REACH[2][s] = leap(s);
        REACH[3][s] = slide(s, 4, 8, 0);
        REACH[4][s] = slide(s, 0, 4, 0);
        REACH[5][s] = REACH[3][s] | REACH[4][s];
    }
    int slots[6], n = 0;
    for (int k = 0; k < 6; k++) {
        slots[k] = 0;
        for (int s = 0; s < 64; s++) BEFORE[k][s] = slots[k], slots[k] += __builtin_popcountll(REACH[k][s]);
    }
    for (int a = 0; a < 10; a++)
        for (int v = 0; v < 10; v++) {
            PAIR_BASE[a][v] = -1;
            if (TARGETS[a % 5] >> (v % 5) & 1) PAIR_BASE[a][v] = n, n += slots[kind(a)];
        }
    if (n != THREATS) abort();
    n = 0;
    for (int a = 0; a < 64; a++)
        for (int b = 0; b < 64; b++) {
            PAWNS[a][b] = -1;
            if (a < b && a >= 8 && b < 56 && abs((a & 7) - (b & 7)) <= 1) PAWNS[a][b] = (int16_t)(4 * n++);
        }
    if (4 * n != PAIRS) abort();
}

// What one side sees of one row: rows of the three tables, the king's square for the bucket.
typedef struct { int pieces, threats, pairs, king; uint16_t piece[32], pair[128]; uint32_t threat[256]; } View;

static void look(const uint8_t *r, View view[2], int *men) {
    U64 occ;
    memcpy(&occ, r, 8);
    uint8_t sq[32], code[32], board[64];
    int n = 0, black = r[27] & 1;
    U64 reach[32];
    for (U64 o = occ; o && n < 32; o &= o - 1, n++) {
        sq[n] = (uint8_t)__builtin_ctzll(o);
        code[n] = r[8 + n / 2] >> (4 * (n & 1)) & 15;
        board[sq[n]] = code[n];
    }
    for (int i = 0; i < n; i++) {
        int t = code[i] % 6;
        reach[i] = t == 0 ? pawn(sq[i], code[i] / 6) : t == 1 ? REACH[2][sq[i]] : t == 2 ? slide(sq[i], 4, 8, occ)
                 : t == 3 ? slide(sq[i], 0, 4, occ) : t == 4 ? slide(sq[i], 0, 8, occ) : 0;
        reach[i] &= occ;
    }
    *men = n;
    for (int v = 0; v < 2; v++) { // the side to move first
        View *w = view + v;
        int side = black ^ v, king = r[28 + side] ^ side * 56, mirror = (king & 7) >= 4 ? 7 : 0, flip = side * 56 | mirror;
        int own[16], at[16], pawns = 0;
        w->king = king ^ mirror;
        w->pieces = w->threats = w->pairs = 0;
        for (int i = 0; i < n; i++) {
            int c = (code[i] / 6) ^ side, t = code[i] % 6, f = sq[i] ^ flip;
            w->piece[w->pieces++] = (uint16_t)(c * 384 + t * 64 + f);
            if (t == 5) continue;
            int a = c * 5 + t, k = kind(a);
            for (U64 o = reach[i]; o; o &= o - 1) {
                int to = __builtin_ctzll(o), target = board[to], tt = target % 6, s = to ^ flip;
                if (tt == 5) continue;
                int base = PAIR_BASE[a][((target / 6) ^ side) * 5 + tt];
                if (base < 0 || (tt == t && f > s)) continue; // two of a kind attack each other: counted once
                w->threat[w->threats++] = (uint32_t)(base + BEFORE[k][f] + __builtin_popcountll(REACH[k][f] & ((1ull << s) - 1)));
            }
        }
        for (int s = 8; s < 56; s++) { // pawns in the view's order of squares
            int real = s ^ flip;
            if (occ >> real & 1 && board[real] % 6 == 0 && pawns < 16) at[pawns] = s, own[pawns++] = (board[real] / 6) ^ side;
        }
        for (int i = 0; i < pawns; i++)
            for (int j = i + 1; j < pawns; j++)
                if (PAWNS[at[i]][at[j]] >= 0 && w->pairs < 128) w->pair[w->pairs++] = (uint16_t)(PAWNS[at[i]][at[j]] + 2 * own[i] + own[j]);
    }
}

// ---- the networks ----

typedef struct {
    int hidden, buckets, l1, scale, threat_hidden, has_threats, has_pairs;
    uint8_t bucket[32];
    int8_t *ft, *threat, *pair, *l1_w[HEADS], *l2_w[HEADS];
    int16_t *bias, l3_w[HEADS][L2];
    int32_t l1_b[HEADS][32], l2_b[HEADS][L2], l3_b[HEADS];
} Net;

void net_free(Net *n) {
    if (!n) return;
    free(n->ft), free(n->threat), free(n->pair), free(n->bias);
    for (int h = 0; h < HEADS; h++) free(n->l1_w[h]), free(n->l2_w[h]);
    free(n);
}

static void *part(FILE *f, size_t bytes, int *ok) {
    void *p = malloc(bytes + 64);
    if (!p || fread(p, 1, bytes, f) != bytes) *ok = 0;
    return p;
}

// NULL when the file is not a whole network this program can read.
Net *net_load(const char *path) {
    static pthread_once_t once = PTHREAD_ONCE_INIT;
    pthread_once(&once, tables);
    uint32_t w[16];
    FILE *f = fopen(path, "rb");
    if (!f) return NULL;
    int ok = fread(w, 4, 16, f) == 16 && !memcmp(w, "MGNA", 4) && w[1] == 3;
    Net *n = calloc(1, sizeof *n);
    if (ok) {
        n->hidden = (int)w[2], n->buckets = (int)w[3], n->l1 = w[4] >> 16 ? (int)(w[4] >> 16) : 16, n->scale = (int)w[13];
        memcpy(n->bucket, (char *)w + 20, 32);
        int threats = w[14] & 255, ranks = w[14] >> 9 & 7;
        n->has_threats = threats == 2, n->has_pairs = w[14] >> 8 & 1;
        n->threat_hidden = w[15] ? (int)w[15] : n->hidden;
        ok = n->hidden > 0 && n->hidden <= WIDEST && !(n->hidden & 1) && n->buckets >= 1 && n->buckets <= 32 && n->l1 <= 32
          && n->threat_hidden <= n->hidden && (threats == 0 || threats == 2) && (!n->has_pairs || (n->has_threats && (ranks == 0 || ranks == 5)))
          && w[14] >> 12 == 0;
        for (int i = 0; i < 32; i++) ok = ok && n->bucket[i] < n->buckets;
    }
    if (ok) {
        n->ft = part(f, (size_t)n->buckets * 768 * n->hidden, &ok);
        n->bias = part(f, 2 * (size_t)n->hidden, &ok);
        for (int h = 0; h < HEADS && ok; h++) {
            n->l1_w[h] = part(f, (size_t)n->l1 * n->hidden, &ok);
            ok = ok && fread(n->l1_b[h], 4, n->l1, f) == (size_t)n->l1;
            n->l2_w[h] = part(f, (size_t)L2 * 2 * n->l1, &ok);
            ok = ok && fread(n->l2_b[h], 4, L2, f) == L2 && fread(n->l3_w[h], 2, L2, f) == L2 && fread(&n->l3_b[h], 4, 1, f) == 1;
        }
        if (ok && n->has_threats) n->threat = part(f, (size_t)THREATS * n->threat_hidden, &ok);
        if (ok && n->has_pairs) n->pair = part(f, (size_t)PAIRS * n->threat_hidden, &ok);
        ok = ok && fgetc(f) == EOF;
    }
    fclose(f);
    if (!ok) { net_free(n); return NULL; }
    return n;
}

static inline void add(int16_t *restrict a, const int8_t *restrict w, int n) { for (int i = 0; i < n; i++) a[i] = (int16_t)(a[i] + w[i]); }
static inline int clamp(int x, int hi) { return x < 0 ? 0 : x > hi ? hi : x; }
static inline float unit(float x) { return x < 0 ? 0 : x > 1 ? 1 : x; }

static float answer(const Net *n, const View *view, int men, int exact) {
    int16_t a[WIDEST];
    uint8_t x[WIDEST];
    int H = n->hidden, half = H / 2, K = n->threat_hidden, L1 = n->l1, head = (men - 2) / 4;
    head = head < 0 ? 0 : head > HEADS - 1 ? HEADS - 1 : head;
    for (int v = 0; v < 2; v++) {
        const View *w = view + v;
        const int8_t *ft = n->ft + (size_t)n->bucket[(w->king >> 3) * 4 + (w->king & 7)] * 768 * H;
        memcpy(a, n->bias, 2 * (size_t)H);
        for (int i = 0; i < w->pieces; i++) add(a, ft + (size_t)w->piece[i] * H, H);
        if (n->threat)
            for (int i = 0; i < w->threats; i++) {
                if (i + 4 < w->threats) __builtin_prefetch(n->threat + (size_t)w->threat[i + 4] * K);
                add(a, n->threat + (size_t)w->threat[i] * K, K);
            }
        if (n->pair) for (int i = 0; i < w->pairs; i++) add(a, n->pair + (size_t)w->pair[i] * K, K);
        for (int i = 0; i < half; i++) x[v * half + i] = (uint8_t)((clamp(a[i], 255) * clamp(a[i + half], 255) + 256) >> 9);
    }
    int32_t y1[32];
    for (int j = 0; j < L1; j++) {
        const int8_t *w = n->l1_w[head] + (size_t)j * H;
        int32_t s = 0;
        for (int i = 0; i < H; i++) s += (int32_t)x[i] * w[i];
        y1[j] = s + n->l1_b[head][j];
    }
    if (exact) {
        int32_t x2[64], y;
        int64_t total = (int64_t)n->l3_b[head] + 16 * (int64_t)y1[L1 - 1];
        for (int j = 0; j < L1; j++) {
            int64_t c = y1[j] < -16383 ? -16383 : y1[j] > 16383 ? 16383 : y1[j];
            c = (c * c + (1 << 18)) >> 19;
            x2[j] = c > 127 ? 127 : (int32_t)c;
            x2[L1 + j] = clamp((y1[j] + 32) >> 6, 127);
        }
        for (int j = 0; j < L2; j++) {
            y = n->l2_b[head][j];
            for (int i = 0; i < 2 * L1; i++) y += x2[i] * n->l2_w[head][(size_t)j * 2 * L1 + i];
            total += (int64_t)clamp((y + 32) >> 6, 127) * n->l3_w[head][j];
        }
        return (float)(total * n->scale / (127ll * 1024 * 1024));
    }
    float x2[64], total = (float)n->l3_b[head] / (127.f * 1024) + (float)y1[L1 - 1] / 8128;
    for (int j = 0; j < L1; j++) {
        float y = (float)y1[j] / 8128;
        x2[j] = unit(y * y * (8128.f * 8128 / 524288 / 127));
        x2[L1 + j] = unit(y);
    }
    for (int j = 0; j < L2; j++) {
        float y = (float)n->l2_b[head][j] / 8128;
        for (int i = 0; i < 2 * L1; i++) y += x2[i] * n->l2_w[head][(size_t)j * 2 * L1 + i] / 64;
        total += unit(y) * n->l3_w[head][j] / 1024;
    }
    return total * n->scale / 1024;
}

typedef struct { Net **nets; int n, exact; const uint8_t *rows; long count; float *out; atomic_long next; } Job;

static void *work(void *arg) {
    Job *j = arg;
    View (*view)[2] = malloc(sizeof(View[2]) * BLOCK);
    int *men = malloc(sizeof(int) * BLOCK);
    if (!view || !men) abort();
    for (long at; (at = atomic_fetch_add(&j->next, BLOCK)) < j->count;) {
        int m = j->count - at < BLOCK ? (int)(j->count - at) : BLOCK;
        for (int i = 0; i < m; i++) look(j->rows + (at + i) * RECORD, view[i], men + i);
        for (int k = 0; k < j->n; k++)
            for (int i = 0; i < m; i++) j->out[(at + i) * j->n + k] = answer(j->nets[k], view[i], men[i], j->exact);
    }
    free(view), free(men);
    return NULL;
}

// out[row x n + net]: each network's evaluation in centipawns, seen by the side to move.
void nets_eval(Net **nets, int n, const uint8_t *rows, long count, float *out, int threads, int exact) {
    Job j = {nets, n, exact, rows, count, out, 0};
    pthread_t t[256];
    threads = threads < 1 ? 1 : threads > 256 ? 256 : threads;
    for (int i = 1; i < threads; i++) if (pthread_create(t + i, NULL, work, &j)) abort();
    work(&j);
    for (int i = 1; i < threads; i++) pthread_join(t[i], NULL);
}

int net_facts(const Net *n, int *out) {
    out[0] = n->hidden, out[1] = n->buckets, out[2] = n->has_threats ? n->threat_hidden : 0, out[3] = n->has_pairs, out[4] = n->l1;
    return 5;
}
