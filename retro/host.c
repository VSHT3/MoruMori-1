/* The program around MoruMori-1 for systems that Rust does not know.
 *
 * The engine is compiled to WebAssembly and that to C (translate.sh); this file
 * is everything it asks of the outside: its memory, the network, the clock,
 * lines from the input, text to the output, and whether a `stop` has come.
 * The network is the end of the program file itself, or the file
 * MORUMORI.NNU in the current folder.
 *
 * One part per system: DOS (DJGPP), Windows (nothing but KERNEL32.DLL, and
 * only calls that Windows 95 has), and everything with POSIX.
 *
 * To the engine the calls are WASI's (wasi_snapshot_preview1); numbers there
 * are little-endian whatever the machine.
 */
#include <string.h>

#include "engine.h"
#include "sizes.h" /* of the network file and the engine's function table */

#define NETWORK_FILE "MORUMORI.NNU"
/* With a hash table of 1 MB; the default one wants 16 MB more. */
#define LEAST_MEMORY (NETWORK_MEMORY + (18u << 20))

static w2c_morumori* engine;

/* ---------------------------------------------------------------- systems */

/* What a system has to offer. */
static uint64_t os_nanos(void);
static void os_exit(int code);
static void os_write(int fd, const char* text, unsigned n);
/* Waits for input; the bytes read, 0 at its end. */
static int os_read(char* to, unsigned room);
/* Does not wait; the bytes read, 0 for nothing yet, or: */
enum { INPUT_ENDS = -1, INPUT_DEAF = -2 }; /* deaf: no way to tell */
static int os_look(char* to, unsigned room);
static int os_is_terminal(int fd);
/* `*size` bytes of address space, less if there is not so much. */
static uint8_t* os_reserve(size_t* size);
/* Makes a part of it usable and zero; 0 if the system refuses. */
static int os_commit(uint8_t* at, size_t n);
/* Opens a file at the network, which is its last NETWORK_BYTES. */
static int os_open_network(const char* path);
static int os_read_network(uint8_t* to, unsigned n);
static void os_close_network(void);

static void say(int fd, const char* text) { os_write(fd, text, strlen(text)); }

#if defined(__DJGPP__)
/* Keys typed while the engine thinks, which DOS hands over one by one: shown,
 * and corrected with Backspace. */
static int typed(int key, char* to, unsigned n) {
  char c = (char)key;
  if (key == '\r') {
    say(1, "\n");
    to[n] = '\n';
    return n + 1;
  }
  if (key == 8) {
    if (n > 0) {
      say(1, "\b \b");
      n--;
    }
  } else if (key >= ' ') {
    os_write(1, &c, 1);
    to[n++] = c;
  }
  return n;
}
#endif

#if defined(__DJGPP__)
#include <conio.h>
#include <crt0.h>
#include <dpmi.h>
#include <fcntl.h>
#include <stdlib.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

unsigned _stklen = 4u << 20;
int _crt0_startup_flags = _CRT0_FLAG_NONMOVE_SBRK;

static uint64_t os_nanos(void) {
  /* 1,193,180 a second, from a timer that starts again at midnight. */
  static uclock_t last, days;
  uclock_t now = uclock();
  if (now + days < last) days += (uclock_t)86400 * UCLOCKS_PER_SEC;
  last = now + days;
  return (uint64_t)last * 1000000 / UCLOCKS_PER_SEC * 1000;
}
static void os_exit(int code) { exit(code); }
static void os_write(int fd, const char* text, unsigned n) { write(fd, text, n); }
static int os_read(char* to, unsigned room) {
  int n = read(0, to, room);
  return n < 0 ? 0 : n;
}
static int os_look(char* to, unsigned room) {
  int n = 0;
  if (!isatty(0)) return INPUT_DEAF;
  while (n + 1 < (int)room && kbhit()) n = typed(getch(), to, n);
  return n;
}
static uint8_t* os_reserve(size_t* size) {
  /* All real memory that is free, and on a small machine what the engine
   * needs at least: the DPMI host keeps the rest on the disk. */
  size_t real = _go32_dpmi_remaining_physical_memory();
  void* p;
  real -= real > 2 << 20 ? 1 << 20 : 0;
  if (real < LEAST_MEMORY) real = LEAST_MEMORY;
  if (*size > real) *size = real;
  while (!(p = malloc(*size)) && *size > 1 << 20) *size -= 1 << 20;
  return p;
}
static int os_commit(uint8_t* at, size_t n) {
  memset(at, 0, n);
  return 1;
}

#elif defined(_WIN32)
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static HANDLE in, out[3];

/* The few functions of the C library that are used here or by the compiler. */
void* memcpy(void* to, const void* from, size_t n) {
  void* at = to;
  size_t words = n / 4;
  __asm__ volatile("rep movsl\n\tmovl %3, %%ecx\n\trep movsb" : "+D"(at), "+S"(from), "+c"(words) : "rm"(n & 3) : "memory");
  return to;
}
void* memmove(void* to, const void* from, size_t n) {
  char* last = (char*)to + n - 1;
  const char* source = (const char*)from + n - 1;
  if ((uintptr_t)to - (uintptr_t)from >= n) return memcpy(to, from, n);
  __asm__ volatile("std\n\trep movsb\n\tcld" : "+D"(last), "+S"(source), "+c"(n) : : "memory");
  return to;
}
void* memset(void* to, int value, size_t n) {
  void* at = to;
  size_t words = n / 4;
  __asm__ volatile("rep stosl\n\tmovl %3, %%ecx\n\trep stosb"
                   : "+D"(at), "+c"(words)
                   : "a"((value & 255) * 0x01010101u), "rm"(n & 3)
                   : "memory");
  return to;
}
int memcmp(const void* a, const void* b, size_t n) {
  const unsigned char *x = a, *y = b;
  for (; n > 0; n--, x++, y++)
    if (*x != *y) return *x - *y;
  return 0;
}
void* memchr(const void* text, int c, size_t n) {
  const unsigned char* p = text;
  for (; n > 0; n--, p++)
    if (*p == (unsigned char)c) return (void*)p;
  return NULL;
}
size_t strlen(const char* text) {
  size_t n = 0;
  while (text[n]) n++;
  return n;
}
char* strchr(const char* text, int c) {
  for (;; text++) {
    if (*text == (char)c) return (char*)text;
    if (!*text) return NULL;
  }
}

static uint64_t os_nanos(void) {
  static DWORD last, wraps; /* milliseconds, from 0 again after 49 days */
  static LARGE_INTEGER rate;
  static int fine = -1;
  LARGE_INTEGER now;
  DWORD ms;
  if (fine < 0) fine = QueryPerformanceFrequency(&rate) && rate.QuadPart > 0;
  if (fine && QueryPerformanceCounter(&now))
    return (uint64_t)(now.QuadPart / rate.QuadPart) * 1000000000u +
           (uint64_t)(now.QuadPart % rate.QuadPart) * 1000000u / (uint64_t)rate.QuadPart * 1000u;
  ms = GetTickCount();
  if (ms < last) wraps++;
  last = ms;
  return (((uint64_t)wraps << 32) + ms) * 1000000u;
}
static void os_exit(int code) { ExitProcess(code); }
static void os_write(int fd, const char* text, unsigned n) {
  DWORD done;
  while (n > 0 && WriteFile(out[fd], text, n, &done, NULL) && done > 0) {
    text += done;
    n -= done;
  }
}

/* A thread of its own waits for the input: nothing else can look whether there
 * is any for a pipe, a console and what Wine passes on alike. */
static char inbox[4096];
static DWORD inbox_has, inbox_read;
static HANDLE full, empty;

static DWORD WINAPI reader(LPVOID unused) {
  (void)unused;
  do {
    if (!ReadFile(in, inbox, sizeof inbox, &inbox_has, NULL)) inbox_has = 0;
    SetEvent(full);
    WaitForSingleObject(empty, INFINITE);
  } while (inbox_has > 0);
  return 0;
}
/* Waits so long for input; -1 for none, 0 at its end. */
static int take(char* to, unsigned room, DWORD ms) {
  static int ends;
  DWORD n, id;
  if (ends) return 0;
  if (!full) {
    full = CreateEventA(NULL, FALSE, FALSE, NULL);
    empty = CreateEventA(NULL, FALSE, FALSE, NULL);
    CreateThread(NULL, 0, reader, NULL, 0, &id);
  }
  if (inbox_read == 0 && WaitForSingleObject(full, ms) != WAIT_OBJECT_0) return -1;
  if (inbox_has == 0) {
    ends = 1;
    return 0;
  }
  n = inbox_has - inbox_read;
  if (n > room) n = room;
  memcpy(to, inbox + inbox_read, n);
  inbox_read += n;
  if (inbox_read == inbox_has) {
    inbox_read = 0;
    SetEvent(empty);
  }
  return (int)n;
}
static int os_read(char* to, unsigned room) { return take(to, room, INFINITE); }
static int os_look(char* to, unsigned room) {
  int n;
  if (GetFileType(in) == FILE_TYPE_DISK) return INPUT_DEAF;
  n = take(to, room, 0);
  return n > 0 ? n : n == 0 ? INPUT_ENDS : 0;
}
static int os_is_terminal(int fd) {
  (void)fd;
  return 0; /* no colours: the old consoles do not know the codes */
}
static uint8_t* os_reserve(size_t* size) {
  void* p;
  while (!(p = VirtualAlloc(NULL, *size, MEM_RESERVE, PAGE_READWRITE)) && *size > 1 << 20) *size -= *size / 8;
  return p;
}
static int os_commit(uint8_t* at, size_t n) { return VirtualAlloc(at, n, MEM_COMMIT, PAGE_READWRITE) != NULL; }

static HANDLE network = INVALID_HANDLE_VALUE;
static int os_open_network(const char* path) {
  network = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
  return network != INVALID_HANDLE_VALUE &&
         SetFilePointer(network, -(LONG)NETWORK_BYTES, NULL, FILE_END) != 0xFFFFFFFF;
}
static int os_read_network(uint8_t* to, unsigned n) {
  DWORD done;
  return ReadFile(network, to, n, &done, NULL) ? (int)done : 0;
}
static void os_close_network(void) {
  if (network != INVALID_HANDLE_VALUE) CloseHandle(network);
}

#else
#include <fcntl.h>
#include <stdlib.h>
#include <sys/mman.h>
#include <sys/select.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <time.h>
#include <unistd.h>

static uint64_t os_nanos(void) {
#ifdef CLOCK_MONOTONIC
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return (uint64_t)t.tv_sec * 1000000000u + (uint64_t)t.tv_nsec;
#else
  struct timeval t;
  gettimeofday(&t, NULL);
  return (uint64_t)t.tv_sec * 1000000000u + (uint64_t)t.tv_usec * 1000u;
#endif
}
static void os_exit(int code) { exit(code); }
static void os_write(int fd, const char* text, unsigned n) {
  while (n > 0) {
    int done = (int)write(fd, text, n);
    if (done <= 0) return;
    text += done;
    n -= done;
  }
}
static int os_read(char* to, unsigned room) {
  int n = (int)read(0, to, room);
  return n < 0 ? 0 : n;
}
static int os_look(char* to, unsigned room) {
  struct stat st;
  struct timeval none = {0, 0};
  fd_set set;
  int n;
  if (fstat(0, &st) != 0 || S_ISREG(st.st_mode)) return INPUT_DEAF;
  FD_ZERO(&set);
  FD_SET(0, &set);
  if (select(1, &set, NULL, NULL, &none) <= 0) return 0;
  n = os_read(to, room);
  return n > 0 ? n : INPUT_ENDS;
}
static uint8_t* os_reserve(size_t* size) {
  void* p;
#ifndef MAP_ANONYMOUS
#define MAP_ANONYMOUS MAP_ANON
#endif
#ifndef MAP_NORESERVE
#define MAP_NORESERVE 0
#endif
  while ((p = mmap(NULL, *size, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE, -1, 0)) == MAP_FAILED &&
         *size > 1 << 20)
    *size -= *size / 8;
  return p == MAP_FAILED ? NULL : p;
}
static int os_commit(uint8_t* at, size_t n) {
  (void)at, (void)n;
  return 1;
}
#endif

#ifndef _WIN32
static int os_is_terminal(int fd) {
#ifdef __DJGPP__
  (void)fd;
  return 0; /* no colours without ANSI.SYS */
#else
  return isatty(fd);
#endif
}
#ifndef O_BINARY
#define O_BINARY 0
#endif
static int network = -1;
static int os_open_network(const char* path) {
  network = open(path, O_RDONLY | O_BINARY);
  return network >= 0 && lseek(network, -(off_t)NETWORK_BYTES, SEEK_END) != (off_t)-1;
}
static int os_read_network(uint8_t* to, unsigned n) { return (int)read(network, to, n); }
static void os_close_network(void) {
  if (network >= 0) close(network);
}
#endif

/* ----------------------------------------------------------------- memory */

#define PAGE 65536u
#ifndef MOST_MEMORY
#define MOST_MEMORY (1u << 30)
#endif

/* The instance, and behind it the engine's memory with room to grow. */
static uint8_t* space;
static size_t space_size;

static void no_memory(void) {
  say(2, "not enough memory\n");
  os_exit(1);
}

static void make_space(void) {
  size_t aside;
  space_size = MOST_MEMORY;
  space = os_reserve(&space_size);
  if (!space || !os_commit(space, 2 * MEMORY_AFTER)) no_memory();
  /* The engine's address 0 on a multiple of 64. */
  aside = -(uintptr_t)(space + offsetof(w2c_morumori, w2c_memory)) & 63;
  engine = (w2c_morumori*)(space + aside);
}

static int resize(wasm_rt_memory_t* m, size_t size) {
  size_t more = size - m->size;
#if WABT_BIG_ENDIAN
  if (size > (size_t)(m->data_end - space) - 2 * MEMORY_AFTER || !os_commit(m->data_end - size, more)) return 0;
  m->data = m->data_end - size;
#else
  if (size > (size_t)(m->data_end - m->data) || !os_commit(m->data + m->size, more)) return 0;
#endif
  m->size = size;
  m->pages = size / PAGE;
  return 1;
}

void wasm_rt_allocate_memory(wasm_rt_memory_t* m, uint64_t pages, uint64_t most, bool is64, uint32_t page_size) {
  (void)most, (void)is64, (void)page_size;
  m->data = MEMORY_ADDRESS(m, 0);
  m->data_end = space + space_size;
  m->size = m->pages = 0;
  if (!resize(m, (size_t)pages * PAGE)) no_memory();
}

uint64_t wasm_rt_grow_memory(wasm_rt_memory_t* m, uint64_t pages) {
  uint32_t before = m->pages;
  if (pages > space_size / PAGE - before || !resize(m, m->size + (size_t)pages * PAGE)) return UINT32_MAX;
  return before;
}

void wasm_rt_allocate_funcref_table(wasm_rt_funcref_table_t* t, uint32_t size, uint32_t most) {
  static wasm_rt_funcref_t entries[TABLE_ENTRIES];
  (void)most;
  t->data = entries;
  t->size = size;
}

void wasm_rt_trap(wasm_rt_trap_t why) {
  char text[] = "the engine stopped: trap 0\n";
  text[sizeof text - 3] += (char)why;
  say(2, text);
  os_exit(3);
  for (;;) {
  }
}

/* The byte at an address, and numbers made of them. */
static uint8_t* byte_at(u32 at) {
#if WABT_BIG_ENDIAN
  return engine->w2c_memory.data_end - 1 - at;
#else
  return engine->w2c_memory.data + at;
#endif
}
static void put(u32 at, uint64_t value, int bytes) {
  for (; bytes-- > 0; value >>= 8) *byte_at(at++) = (uint8_t)value;
}
static u32 get32(u32 at) {
  return *byte_at(at) | (u32)*byte_at(at + 1) << 8 | (u32)*byte_at(at + 2) << 16 | (u32)*byte_at(at + 3) << 24;
}
static void copy_in(u32 to, const void* from, u32 n) {
#if WABT_BIG_ENDIAN
  const uint8_t* p = from;
  while (n-- > 0) *byte_at(to++) = *p++;
#else
  memcpy(byte_at(to), from, n);
#endif
}

/* ------------------------------------------------------------ the network */

static const char* program = "";

static int network_starts(const char* path) {
  uint8_t magic[4];
  if (os_open_network(path) && os_read_network(magic, 4) == 4 && memcmp(magic, "MGNA", 4) == 0) return 1;
  os_close_network();
  return 0;
}

/* The next bytes of the file, at most `room`; 0 at its end or if there is
 * none. No room: from the beginning again. */
u32 w2c_host_network(struct w2c_host* h, u32 to, u32 room) {
  static uint8_t part[16384];
  static u32 left, known;
  int n;
  (void)h;
  if (room == 0) {
    if (left > 0) os_close_network();
    /* The first four bytes have been read already. */
    known = network_starts(program) || network_starts(NETWORK_FILE) ? 4 : 0;
    left = known ? NETWORK_BYTES : 0;
    return 0;
  }
  if (left == 0) return 0;
  if (known > 0) {
    n = room < known ? room : known;
    copy_in(to, &"MGNA"[4 - known], n);
    known -= n;
  } else {
    if (room > sizeof part) room = sizeof part;
    n = os_read_network(part, left < room ? left : room);
    if (n > 0) copy_in(to, part, n);
  }
  if (n <= 0) n = left = 0;
  left -= n;
  if (left == 0) os_close_network();
  return n;
}

/* -------------------------------------------------------------- the input */

/* What has come and the engine has not read. It gets one line at a time, so
 * that a `stop` behind it is still here when a search asks. */
static char waiting[32768];
static unsigned have;
static int ended;

static void drop(unsigned from, unsigned n) {
  have -= n;
  memmove(waiting + from, waiting + from + n, have - from);
}

/* The length of the line at `from` with its end, or 0. */
static unsigned line_at(unsigned from) {
  const char* end = memchr(waiting + from, '\n', have - from);
  return end ? (unsigned)(end - (waiting + from)) + 1 : 0;
}

static int line_is(unsigned from, const char* word) {
  unsigned n = strlen(word);
  return have - from > n && memcmp(waiting + from, word, n) == 0 && strchr("\r\n \t", waiting[from + n]) != NULL;
}

/* To a running search: 1 for `stop`, 2 for `ponderhit`, 0 for nothing new,
 * -1 if nothing can be heard before the search ends. */
u32 w2c_host_heard(struct w2c_host* h) {
  unsigned from = 0, n;
  (void)h;
  while (!ended && have + 1 < sizeof waiting) {
    int more = os_look(waiting + have, sizeof waiting - have);
    if (more == INPUT_DEAF) return (u32)-1;
    if (more == 0) break;
    if (more == INPUT_ENDS)
      ended = 1;
    else
      have += more;
  }
  while ((n = line_at(from)) != 0) {
    /* These stay for the engine, which knows what to do with them. */
    if (line_is(from, "stop") || line_is(from, "quit")) return 1;
    if (line_is(from, "ponderhit")) {
      drop(from, n);
      return 2;
    }
    if (line_is(from, "isready")) {
      say(1, "readyok\n");
      drop(from, n);
    } else {
      from += n;
    }
  }
  return ended;
}

typedef struct w2c_wasi__snapshot__preview1 wasi;
enum { BADF = 8, NOENT = 44 };

u32 w2c_wasi__snapshot__preview1_fd_read(wasi* w, u32 fd, u32 iovs, u32 count, u32 result) {
  unsigned n;
  u32 room;
  (void)w;
  if (fd != 0 || count == 0) return BADF;
  while (!ended && !line_at(0) && have < sizeof waiting) {
    int more = os_read(waiting + have, sizeof waiting - have);
    if (more <= 0)
      ended = 1;
    else
      have += more;
  }
  n = line_at(0);
  if (n == 0) n = have;
  room = get32(iovs + 4);
  if (n > room) n = room;
  copy_in(get32(iovs), waiting, n);
  drop(0, n);
  put(result, n, 4);
  return 0;
}

/* ----------------------------------------------- the rest of WASI, or less */

u32 w2c_wasi__snapshot__preview1_fd_write(wasi* w, u32 fd, u32 iovs, u32 count, u32 result) {
  char text[512];
  u32 total = 0, i, n = 0;
  (void)w;
  if (fd != 1 && fd != 2) return BADF;
  for (; count-- > 0; iovs += 8) {
    u32 from = get32(iovs), length = get32(iovs + 4);
    for (i = 0; i < length; i++) {
      text[n++] = (char)*byte_at(from + i);
      if (n == sizeof text) {
        os_write(fd, text, n);
        n = 0;
      }
    }
    total += length;
  }
  os_write(fd, text, n);
  put(result, total, 4);
  return 0;
}

u32 w2c_wasi__snapshot__preview1_clock_time_get(wasi* w, u32 id, u64 precision, u32 result) {
  (void)w, (void)id, (void)precision;
  put(result, os_nanos(), 8);
  return 0;
}

static char** args;
static u32 n_args;

u32 w2c_wasi__snapshot__preview1_args_sizes_get(wasi* w, u32 count, u32 bytes) {
  u32 i, n = 0;
  (void)w;
  for (i = 0; i < n_args; i++) n += strlen(args[i]) + 1;
  put(count, n_args, 4);
  put(bytes, n, 4);
  return 0;
}
u32 w2c_wasi__snapshot__preview1_args_get(wasi* w, u32 list, u32 text) {
  u32 i;
  (void)w;
  for (i = 0; i < n_args; i++) {
    u32 n = strlen(args[i]) + 1;
    put(list + 4 * i, text, 4);
    copy_in(text, args[i], n);
    text += n;
  }
  return 0;
}
/* No variables of the environment. */
u32 w2c_wasi__snapshot__preview1_environ_sizes_get(wasi* w, u32 count, u32 bytes) {
  (void)w;
  put(count, 0, 4);
  put(bytes, 0, 4);
  return 0;
}
u32 w2c_wasi__snapshot__preview1_environ_get(wasi* w, u32 list, u32 text) {
  (void)w, (void)list, (void)text;
  return 0;
}

u32 w2c_wasi__snapshot__preview1_fd_fdstat_get(wasi* w, u32 fd, u32 result) {
  (void)w;
  if (fd > 2) return BADF;
  put(result, 0, 8);
  put(result + 8, 0, 8);
  put(result + 16, 0, 8);
  /* 2: a terminal, 4: a file. */
  put(result, os_is_terminal(fd) ? 2 : 4, 1);
  return 0;
}

/* No files beside the network: EvalFile and `review` say so. */
u32 w2c_wasi__snapshot__preview1_path_open(wasi* w, u32 dir, u32 how, u32 path, u32 length, u32 open, u64 rights, u64 more, u32 flags,
                                           u32 result) {
  (void)w, (void)dir, (void)how, (void)path, (void)length, (void)open, (void)rights, (void)more, (void)flags, (void)result;
  return NOENT;
}
u32 w2c_wasi__snapshot__preview1_fd_close(wasi* w, u32 fd) {
  (void)w, (void)fd;
  return BADF;
}
u32 w2c_wasi__snapshot__preview1_fd_filestat_get(wasi* w, u32 fd, u32 result) {
  (void)w, (void)fd, (void)result;
  return BADF;
}
u32 w2c_wasi__snapshot__preview1_fd_prestat_get(wasi* w, u32 fd, u32 result) {
  (void)w, (void)fd, (void)result;
  return BADF;
}
u32 w2c_wasi__snapshot__preview1_fd_prestat_dir_name(wasi* w, u32 fd, u32 path, u32 length) {
  (void)w, (void)fd, (void)path, (void)length;
  return BADF;
}
void w2c_wasi__snapshot__preview1_proc_exit(wasi* w, u32 code) {
  (void)w;
  os_exit((int)code);
}

/* -------------------------------------------------------------- the start */

static void run(void) {
#if defined(__i386__) && !defined(__SSE2_MATH__)
  /* The 387 rounds to 64 bits of mantissa; the engine's numbers have 53. */
  unsigned short control = 0x27F;
  __asm__ volatile("fldcw %0" : : "m"(control));
#endif
  make_space();
  wasm2c_morumori_instantiate(engine, NULL, NULL);
  w2c_morumori_0x5Fstart(engine);
  os_exit(0);
}

#ifdef _WIN32
/* Without a C library there is no main: its work, for a simple command line. */
void start(void) {
  static char text[4096], path[MAX_PATH + 1], *list[64];
  char* to = text;
  const char* from = GetCommandLineA();
  in = GetStdHandle(STD_INPUT_HANDLE);
  out[1] = GetStdHandle(STD_OUTPUT_HANDLE);
  out[2] = GetStdHandle(STD_ERROR_HANDLE);
  while (*from && n_args < 64 && to < text + sizeof text - 1) {
    int quoted = 0;
    while (*from == ' ' || *from == '\t') from++;
    if (!*from) break;
    list[n_args++] = to;
    for (; *from && (quoted || (*from != ' ' && *from != '\t')) && to < text + sizeof text - 1; from++) {
      if (*from == '"')
        quoted = !quoted;
      else
        *to++ = *from;
    }
    *to++ = 0;
  }
  args = list;
  if (GetModuleFileNameA(NULL, path, MAX_PATH) > 0) program = path;
  run();
}
#else
int main(int argc, char** argv) {
  n_args = argc;
  args = argv;
#ifdef __linux__
  program = "/proc/self/exe"; /* also when found through PATH */
#else
  if (argc > 0) program = argv[0];
#endif
  run();
  return 0;
}
#endif
