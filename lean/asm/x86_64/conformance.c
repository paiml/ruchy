/* Tests for the model, part two: runs the tests of Conformance.lean on this
 * processor and compares. Then calls the two whole functions on slices that lie next
 * to pages that may not be read.
 *
 *   conformance count.bytes parse_simple.bytes < tests
 *
 * The state is put into the processor by returning from a signal handler: the
 * kernel then loads all registers and flags from the context of the signal. The
 * trap flag is set, so the processor stops after one instruction with the next
 * signal, and the handler finds the new state in the context.
 */
#define _GNU_SOURCE
#include <cpuid.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <ucontext.h>

enum { PAGE = 4096, FLAGS = 0xcd5, TRAP = 0x100 };
#define CODE ((uint8_t *)0x10000000)
#define DATA ((uint8_t *)0x20000000)

struct state { uint64_t pc, flags, g[16]; uint8_t v[16][64]; };
struct test {
  uint8_t code[16];
  struct state before;
  uint64_t stuck, open;
  struct state after;
};

/* The registers in the order of their numbers in machine code. */
static const int reg[16] = {REG_RAX, REG_RCX, REG_RDX, REG_RBX, REG_RSP, REG_RBP, REG_RSI, REG_RDI,
                            REG_R8,  REG_R9,  REG_R10, REG_R11, REG_R12, REG_R13, REG_R14, REG_R15};
static struct test t;
static uint8_t memory[PAGE], frame[16384];
static gregset_t home;
static unsigned frame_size, high_at;  /* where the bits 256 to 511 are; 0: there are none */
static unsigned long tests, stuck, jumps, bad;

static void die(const char *what) { fprintf(stderr, "conformance: %s\n", what); exit(1); }

static void get(void *to, size_t n) { if (fread(to, 1, n, stdin) != n) die("the tests end too early"); }

/* Reads or writes the vector registers in the XSAVE area of a signal context. */
static void vectors(uint8_t *x, uint8_t v[16][64], int write) {
  uint64_t *have = (uint64_t *)(x + 512);
  struct { unsigned at, size, part; } p[3] = {{160, 16, 1}, {576, 16, 2}, {high_at, 32, 6}};
  unsigned from = 0;
  for (int k = 0; k < 3; from += p[k].size, k++)
    for (int i = 0; i < 16; i++) {
      uint8_t *a = x + p[k].at + i * p[k].size, *b = v[i] + from;
      if (k == 2 && !high_at) memset(b, 0, 32);
      else if (write) memcpy(a, b, p[k].size), *have |= 1ull << p[k].part;
      else if (*have >> p[k].part & 1) memcpy(b, a, p[k].size);
      else memset(b, 0, p[k].size);
    }
}

static void differ(const char *what) {
  if (bad++ < 20) {
    fprintf(stderr, "conformance: test %lu differs in %s; instruction", tests, what);
    for (int i = 0; i < 16; i++) fprintf(stderr, " %02x", t.code[i]);
    fprintf(stderr, "\n");
  }
}

static void compare(int sig, gregset_t g, uint8_t *x) {
  struct state now;
  if (sig != (t.stuck ? SIGSEGV : SIGTRAP)) { differ(t.stuck ? "a fault that did not come" : "a fault"); return; }
  if ((uint64_t)g[REG_RIP] != t.after.pc) differ("the program counter");
  if ((g[REG_EFL] ^ t.after.flags) & FLAGS & ~t.open) differ("the flags");
  for (int i = 0; i < 16; i++)
    if ((uint64_t)g[reg[i]] != t.after.g[i]) { differ("a general register"); break; }
  vectors(x, now.v, 0);
  if (!high_at) for (int i = 0; i < 16; i++) memset(t.after.v[i] + 32, 0, 32);
  if (memcmp(now.v, t.after.v, sizeof now.v)) differ("a vector register");
  if (memcmp(DATA, memory, PAGE)) die("the memory has changed");
}

static void handler(int sig, siginfo_t *info, void *context) {
  mcontext_t *c = &((ucontext_t *)context)->uc_mcontext;
  uint8_t *x = (uint8_t *)c->fpregs;
  uint64_t n;
  (void)info;
  if (sig == SIGUSR1) { memcpy(home, c->gregs, sizeof home); memcpy(frame, x, frame_size); }
  else {
    tests++; stuck += t.stuck; jumps += (uint64_t)c->gregs[REG_RIP] - t.before.pc > 15;
    compare(sig, c->gregs, x);
  }
  get(&n, sizeof n);
  if (!n) { memcpy(c->gregs, home, sizeof home); memcpy(x, frame, frame_size); return; }
  get(&t, sizeof t);
  memcpy((uint8_t *)t.before.pc, t.code, sizeof t.code);
  for (int i = 0; i < 16; i++) c->gregs[reg[i]] = t.before.g[i];
  c->gregs[REG_RIP] = t.before.pc;
  c->gregs[REG_EFL] = (c->gregs[REG_EFL] & ~(uint64_t)FLAGS) | t.before.flags | TRAP;
  vectors(x, t.before.v, 1);
}

static void *map(void *at, size_t n, int prot) {
  void *p = mmap(at, n, prot, MAP_PRIVATE | MAP_ANONYMOUS | (at ? MAP_FIXED_NOREPLACE : 0), -1, 0);
  if (p == MAP_FAILED || (at && p != at)) die("mmap");
  return p;
}

/* Room for slices, between two closed pages. */
enum { ROOM = 18 * PAGE };
static uint8_t *room;

static void open_room(void) { if (mprotect(room, ROOM, PROT_READ | PROT_WRITE)) die("mprotect"); }
static void close_room(void) { if (mprotect(room, ROOM, PROT_READ)) die("mprotect"); }

static void load(const char *file) {
  FILE *f = fopen(file, "r");
  unsigned b, size = 0;
  if (!f) die(file);
  memset(CODE, 0xcc, PAGE);
  while (fscanf(f, "%2x", &b) == 1) CODE[size++] = b;
  fclose(f);
}

/* Calls of the whole functions with slices at both ends of the room. */
static unsigned long whole_count(const char *file) {
  size_t (*count)(const uint8_t *, size_t, uint8_t) = (void *)CODE;
  unsigned long calls = 0;
  load(file);
  open_room();
  for (int i = 0; i < ROOM; i++) room[i] = rand() % 3 ? 0x61 : rand();
  close_room();
  for (size_t n = 0; n <= ROOM; n += n < 1300 ? 1 : 997)
    for (int end = 0; end < 2; end++)
      for (int k = 0; k < 4; k++, calls++) {
        const uint8_t *p = end ? room + ROOM - n : room;
        uint8_t c = k ? k == 1 ? 0x61 : rand() : 0;
        size_t want = 0;
        for (size_t i = 0; i < n; i++) want += p[i] == c;
        if (count(p, n, c) != want) die("count gives a wrong number");
      }
  return calls;
}

/* The texts have numbers of at most 6 digits, of up to 30, more bytes that are no
 * digits, or any bytes. */
static unsigned long whole_parse(const char *file) {
  uint64_t (*parse)(const uint8_t *, size_t) = (void *)CODE;
  static const int longest[] = {6, 30, 2, 0};
  unsigned long calls = 0;
  load(file);
  for (int k = 0; k < 4; k++) {
    open_room();
    for (int i = 0, left = 0; i < ROOM; i++) {
      if (!longest[k]) room[i] = rand();
      else if (left) room[i] = rand() % 500 ? '0' + rand() % 10 : rand(), left--;
      else room[i] = rand() % 48, left = rand() % (longest[k] + 1);
    }
    close_room();
    for (size_t n = 0; n <= ROOM; n += n < 1300 ? 1 : 997)
      for (int end = 0; end < 2; end++, calls++) {
        const uint8_t *p = end ? room + ROOM - n : room;
        uint64_t want = 0, field = 0;
        for (size_t i = 0; i < n; i++)
          if (p[i] >= 48) field = field * 10 + p[i] - 48;
          else want += field, field = 0;
        if (parse(p, n) != want + field) die("parse gives a wrong number");
      }
  }
  return calls;
}

int main(int argc, char **argv) {
  unsigned a, b, c, d;
  static uint8_t stack[1 << 17];
  stack_t alt = {.ss_sp = stack, .ss_size = sizeof stack};
  struct sigaction act = {.sa_sigaction = handler, .sa_flags = SA_SIGINFO | SA_ONSTACK};
  int sig[] = {SIGUSR1, SIGTRAP, SIGSEGV, SIGBUS, SIGILL};
  if (argc != 3) die("which files have the bytes of the functions?");
  if (!__builtin_cpu_supports("avx2") || !__builtin_cpu_supports("bmi2") || !__builtin_cpu_supports("popcnt"))
    die("this processor lacks AVX2, BMI2 or POPCNT");
  __cpuid_count(13, 0, a, b, c, d);
  frame_size = b;
  if (frame_size > sizeof frame) die("the state of this processor is larger than expected");
  if (a & 1 << 6) { __cpuid_count(13, 6, a, b, c, d); high_at = b; }
  memset(map(CODE, PAGE, PROT_READ | PROT_WRITE | PROT_EXEC), 0xcc, PAGE);
  map(DATA - PAGE, 3 * PAGE, PROT_NONE);
  mprotect(DATA, PAGE, PROT_READ | PROT_WRITE);
  get(memory, PAGE);
  memcpy(DATA, memory, PAGE);
  mprotect(DATA, PAGE, PROT_READ);
  sigaltstack(&alt, 0);
  for (int i = 0; i < 5; i++) sigaction(sig[i], &act, 0);
  raise(SIGUSR1);
  for (int i = 0; i < 5; i++) signal(sig[i], SIG_DFL);
  if (bad) { fprintf(stderr, "conformance: %lu differences in %lu tests\n", bad, tests); return 1; }
  printf("%lu tests, %lu of them faults and %lu jumps, %d bits of each vector register: no difference\n",
         tests, stuck, jumps, high_at ? 512 : 256);
  room = map(0, ROOM + 2 * PAGE, PROT_NONE) + PAGE;
  srand(1);
  printf("%lu calls of count next to closed pages: all right\n", whole_count(argv[1]));
  printf("%lu calls of parse next to closed pages: all right\n", whole_parse(argv[2]));
  return 0;
}
