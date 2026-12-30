// A C library for the tests: structs, strings, recursion, function pointers, 64-bit and
// floating-point arithmetic, varied control flow. Built by build.sh.
typedef unsigned char u8;
typedef unsigned int u32;
typedef unsigned long long u64;
typedef long long i64;
#define EXPORT(n) __attribute__((export_name(#n)))

extern __attribute__((import_module("env"), import_name("report"))) void report(int, double);
extern __attribute__((import_module("env"), import_name("scale"))) double scale(double, int);

static u8 heap[70000];
static u32 table[256];
static const char greeting[] = "Hello from C: caf\xc3\xa9, a string long enough to go as text.";
int counter = 3;

EXPORT(buffer) u8 *buffer(void) { return heap; }
EXPORT(greeting) const char *greet(void) { return greeting; }

EXPORT(crc32) u32 crc32(const u8 *p, int n) {
  if (!table[1])
    for (u32 i = 0; i < 256; i++) {
      u32 c = i;
      for (int k = 0; k < 8; k++) c = c & 1 ? 0xedb88320u ^ (c >> 1) : c >> 1;
      table[i] = c;
    }
  u32 c = ~0u;
  while (n--) c = table[(c ^ *p++) & 255] ^ (c >> 8);
  return ~c;
}

EXPORT(fnv64) u64 fnv64(const u8 *p, int n) {
  u64 h = 0xcbf29ce484222325ull;
  for (int i = 0; i < n; i++) h = (h ^ p[i]) * 0x100000001b3ull;
  return h;
}

static int less(int a, int b) { return a < b; }
static int more(int a, int b) { return a > b; }
static int odd_first(int a, int b) { return (a & 1) != (b & 1) ? (a & 1) > (b & 1) : a < b; }
static int (*const orders[])(int, int) = {less, more, odd_first};

EXPORT(sort) void sort(int *a, int n, int order) {
  int (*before)(int, int) = orders[order];
  if (n < 2) return;
  int p = a[n / 2], i = 0, j = n - 1;
  for (;;) {
    while (before(a[i], p)) i++;
    while (before(p, a[j])) j--;
    if (i >= j) break;
    int t = a[i]; a[i++] = a[j]; a[j--] = t;
  }
  sort(a, i, order);
  sort(a + i, n - i, order);
}

struct body { double x, y, vx, vy; float m; };
EXPORT(orbit) double orbit(int steps) {
  struct body b[3] = {{0, 0, 0, 0, 1000}, {100, 0, 0, 3, 1}, {-60, 20, 1, -3.5, 2.5f}};
  for (int s = 0; s < steps; s++) {
    for (int i = 0; i < 3; i++)
      for (int j = 0; j < 3; j++) {
        if (i == j) continue;
        double dx = b[j].x - b[i].x, dy = b[j].y - b[i].y, d2 = dx * dx + dy * dy + 0.5;
        double f = b[j].m / (d2 * __builtin_sqrt(d2)) * 0.1;
        b[i].vx += dx * f;
        b[i].vy += dy * f;
      }
    for (int i = 0; i < 3; i++) b[i].x += b[i].vx * 0.1, b[i].y += b[i].vy * 0.1;
  }
  return b[1].x * 1000 + b[2].y;
}

EXPORT(floats) float floats(float a, float b, int n) {
  float s = 0;
  for (int i = 1; i <= n; i++) s += a / (float)i - b * s + __builtin_sqrtf((float)i);
  return s;
}

EXPORT(tokens) int tokens(const char *s) {
  // A switch, for br_table.
  int score = 0;
  for (; *s; s++) switch (*s) {
      case 'a': score += 1; break;
      case 'b': score *= 3; break;
      case 'c': score ^= 0x55; break;
      case 'd': score -= 7; // on
      case 'e': score <<= 1; break;
      case 'f': return score;
      default: score += *s;
    }
  return score;
}

EXPORT(collatz) int collatz(i64 n) {
  int k = 0;
  while (n != 1) n = n & 1 ? 3 * n + 1 : n / 2, k++;
  return k;
}

EXPORT(digits) int digits(u64 n, char *out) {
  char t[24];
  int k = 0, r;
  do t[k++] = '0' + n % 10; while (n /= 10);
  for (r = 0; k; r++) out[r] = t[--k];
  return r;
}

EXPORT(callback) double callback(int n) {
  double s = 0;
  for (int i = 0; i < n; i++) s += scale(i + 0.5, i), report(i, s);
  return s;
}

EXPORT(count) int count(int by) { return counter += by; }
EXPORT(divide) int divide(int a, int b) { return a / b; }
EXPORT(grow) int grow(int pages) {
  int old = __builtin_wasm_memory_grow(0, pages);
  int *top = (int *)(__builtin_wasm_memory_size(0) * 65536u - 4);
  int was = *top;
  *top = 1234567;
  return old * 1000 + was + (*top == 1234567);
}
