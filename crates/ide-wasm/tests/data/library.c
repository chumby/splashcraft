// A library (no main) that uses the C library. tests/run.rs has the results.
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>
#define EXPORT(n) __attribute__((export_name(#n)))

static int ready;
__attribute__((constructor)) static void start(void) { ready = 41; }

EXPORT(alloc) void *alloc(int n) { return malloc(n); }
EXPORT(release) void release(void *p) { free(p); }
EXPORT(hello) int hello(const char *name) { return printf("Hello, %s!\n", name) + ready * 100; }
EXPORT(prompt) void prompt(void) { printf("? "); fflush(stdout); }
// Half of a character, then the rest.
EXPORT(halves) void halves(void) { write(1, "caf\xc3", 4); write(1, "\xa9 \xe6\x97", 4); write(1, "\xa5.", 2); }
EXPORT(errors) void errors(void) { fputs("oh no\n", stderr); }
EXPORT(now) double now(void) { return time(0); }
EXPORT(leave) void leave(int code) { exit(code); }
EXPORT(times) int times(const char *path) {
  struct timespec t[2] = {{1000000000, 123456789}, {4000000000, 987654321}};
  struct stat s;
  if (utimensat(AT_FDCWD, path, t, 0) || stat(path, &s)) return -1;
  return s.st_atim.tv_sec == 1000000000 && s.st_atim.tv_nsec == 123456789 && s.st_mtim.tv_sec == 4000000000 && s.st_mtim.tv_nsec == 987654321;
}
EXPORT(clocks) int clocks(void) {
  struct timespec t;
  clock_getres(CLOCK_REALTIME, &t);
  return t.tv_nsec;
}
EXPORT(terminal) int terminal(void) { return isatty(0) * 4 + isatty(1) * 2 + isatty(2); }
