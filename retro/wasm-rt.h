/* What the C that wasm2c writes needs of its runtime, for one module with one
 * memory and no threads, in the place of wabt's own wasm-rt.h: no C11, no
 * pthread.h, no setjmp. The other half is host.c. */
#ifndef MORUMORI_WASM_RT_H
#define MORUMORI_WASM_RT_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#if defined(__BYTE_ORDER__) && __BYTE_ORDER__ == __ORDER_BIG_ENDIAN__
#define WABT_BIG_ENDIAN 1
#else
#define WABT_BIG_ENDIAN 0
#endif

/* The engine is trusted to stay inside its memory: no checks. */
#define WASM_RT_MEMCHECK_GUARD_PAGES 1
#define WASM_RT_STACK_DEPTH_COUNT 0
#define WASM_RT_SANITY_CHECKS 0
#define WASM_RT_USE_SEGUE 0

#define LIKELY(x) __builtin_expect(!!(x), 1)
#define UNLIKELY(x) __builtin_expect(!!(x), 0)
#define wasm_rt_memcpy __builtin_memcpy
#define wasm_rt_unreachable __builtin_unreachable

typedef enum {
  WASM_RT_TRAP_OOB,
  WASM_RT_TRAP_INT_OVERFLOW,
  WASM_RT_TRAP_DIV_BY_ZERO,
  WASM_RT_TRAP_INVALID_CONVERSION,
  WASM_RT_TRAP_UNREACHABLE,
  WASM_RT_TRAP_CALL_INDIRECT
} wasm_rt_trap_t;
__attribute__((noreturn)) void wasm_rt_trap(wasm_rt_trap_t);

typedef enum { WASM_RT_I32, WASM_RT_I64, WASM_RT_F32, WASM_RT_F64 } wasm_rt_type_t;
typedef void (*wasm_rt_function_ptr_t)(void);
typedef struct wasm_rt_tailcallee_t {
  void (*fn)(void** instance, void* stack, struct wasm_rt_tailcallee_t* next);
} wasm_rt_tailcallee_t;
typedef const char* wasm_rt_func_type_t;
typedef struct {
  wasm_rt_func_type_t func_type;
  wasm_rt_function_ptr_t func;
  wasm_rt_tailcallee_t func_tailcallee;
  void* module_instance;
} wasm_rt_funcref_t;
#define wasm_rt_funcref_null_value ((wasm_rt_funcref_t){NULL, NULL, {NULL}, NULL})
typedef void* wasm_rt_externref_t;
#define wasm_rt_externref_null_value ((wasm_rt_externref_t)NULL)

/* The engine's memory. It begins MEMORY_AFTER bytes behind this struct, which
 * lies in the engine's instance, which every function has at hand: an address
 * is a sum, not a pointer to load first. On a big-endian machine the memory is
 * stored back to front instead, so that a number has the machine's own byte
 * order: address 0 is the byte before data_end. */
#define MEMORY_AFTER 4096
#define MEMORY_ADDRESS(mem, addr) ((uint8_t*)((uintptr_t)(mem) + MEMORY_AFTER + (uintptr_t)(addr)))
typedef struct {
  uint8_t* data;
  uint8_t* data_end;
  size_t size;
  uint32_t pages; /* of 64 KB */
} wasm_rt_memory_t;
typedef struct {
  wasm_rt_funcref_t* data;
  uint32_t size;
} wasm_rt_funcref_table_t;
typedef struct {
  wasm_rt_externref_t* data;
  uint32_t size;
} wasm_rt_externref_table_t;

#define wasm_rt_is_initialized() 1
void wasm_rt_allocate_memory(wasm_rt_memory_t*, uint64_t pages, uint64_t most, bool is64, uint32_t page_size);
uint64_t wasm_rt_grow_memory(wasm_rt_memory_t*, uint64_t pages);
void wasm_rt_allocate_funcref_table(wasm_rt_funcref_table_t*, uint32_t size, uint32_t most);
#define wasm_rt_free_memory(m) ((void)(m))
#define wasm_rt_free_funcref_table(t) ((void)(t))

#endif
