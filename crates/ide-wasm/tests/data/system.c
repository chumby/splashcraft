// The C library on the system interface: output, files, folders, time, the environment.
// tests/run.rs compares what it prints with node's (system.mjs), on a folder on the disk.
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#define TRY(e) (errno = 0, printf("%s: %d %s\n", #e, (int)(e), errno ? strerror(errno) : "ok"))

static int by_name(const void *a, const void *b) { return strcmp(*(char *const *)a, *(char *const *)b); }

static void list(const char *path) {
  char *names[400];
  int n = 0;
  DIR *d = opendir(path);
  printf("[%s]", path);
  if (!d) { printf(" %s\n", strerror(errno)); return; }
  for (struct dirent *e; (e = readdir(d));) {
    if (e->d_name[0] == '.') continue;
    char *s = malloc(strlen(e->d_name) + 2);
    sprintf(s, "%s%s", e->d_name, e->d_type == DT_DIR ? "/" : "");
    names[n++] = s;
  }
  closedir(d);
  qsort(names, n, sizeof *names, by_name);
  unsigned h = 0;
  for (int i = 0; i < n; i++) {
    if (n < 20) printf(" %s", names[i]);
    for (char *p = names[i]; *p; p++) h = h * 31 + *p;
    free(names[i]);
  }
  printf(" (%d, %u)\n", n, h);
}

static void show(const char *path) {
  struct stat s;
  if (stat(path, &s)) printf("%s: %s\n", path, strerror(errno));
  else if (S_ISDIR(s.st_mode)) printf("%s: folder\n", path);
  else printf("%s: file, %d bytes, %d links\n", path, (int)s.st_size, (int)s.st_nlink);
}

int main(int argc, char **argv) {
  setvbuf(stdout, 0, _IOLBF, 1000); // into a file too, as node has it
  for (int i = 1; i < argc; i++) printf("argument %d: '%s'\n", i, argv[i]);
  printf("LANG=%s, NONE=%s\n", getenv("LANG"), getenv("NONE") ? "?" : "none");
  printf("%5d|%-5d|%05x|%lld|%.10g|%e|%a|%s|%c\n", 42, 42, 0xabc, -1234567890123456789LL, M_PI, 1e-300, 0.1, "caf\u00e9 \u65e5\u672c", '!');

  char line[64];
  int a, b;
  while (fgets(line, sizeof line, stdin))
    if (sscanf(line, "%d %d", &a, &b) == 2) printf("%d + %d = %d\n", a, b, a + b);
    else printf("no numbers: %s", line);
  printf("end of input: %d\n", feof(stdin) != 0);

  // Files.
  FILE *f = fopen("in/given.txt", "r");
  if (f) { printf("given: %s", fgets(line, sizeof line, f)); fclose(f); }
  f = fopen("out.txt", "w+");
  for (int i = 0; i < 1000; i++) fprintf(f, "line %d\n", i);
  printf("at %ld\n", ftell(f));
  fseek(f, 50, SEEK_SET);
  printf("read %s", fgets(line, sizeof line, f));
  fseek(f, -9, SEEK_END);
  printf("read %s", fgets(line, sizeof line, f));
  fclose(f);
  f = fopen("out.txt", "a");
  fputs("more\n", f);
  fclose(f);
  show("out.txt");
  TRY(open("out.txt", O_CREAT | O_EXCL | O_WRONLY, 0666));
  TRY(open("nothing.txt", O_RDONLY));
  TRY(open("in", O_WRONLY));
  TRY(open("in/given.txt/x", O_RDONLY));

  int fd = open("sparse.bin", O_RDWR | O_CREAT | O_TRUNC, 0666);
  TRY(pwrite(fd, "xyz", 3, 10));
  TRY(lseek(fd, 0, SEEK_CUR));
  TRY(lseek(fd, -1, SEEK_SET));
  TRY(ftruncate(fd, 12));
  char buf[20];
  memset(buf, '-', sizeof buf);
  TRY(read(fd, buf, 20));
  for (int i = 0; i < 14; i++) printf("%d ", buf[i]);
  TRY(pread(fd, buf, 4, 9));
  TRY(ftruncate(fd, 20));
  TRY(fsync(fd));
  TRY(lseek(fd, 0, SEEK_END));
  TRY(close(fd));
  TRY(close(fd));
  fd = open("sparse.bin", O_RDONLY);
  TRY(write(fd, "x", 1));
  struct timespec when[2] = {{1000000000, 123456000}, {1234567890, 987654000}};
  TRY(futimens(fd, when));
  struct stat s;
  fstat(fd, &s);
  printf("times %lld %lld\n", (long long)s.st_atim.tv_sec, (long long)s.st_mtim.tv_sec); // node drops the rest
  close(fd);

  // Folders.
  TRY(mkdir("a", 0777));
  TRY(mkdir("a", 0777));
  TRY(mkdir("a/b", 0777));
  TRY(mkdir("x/y", 0777));
  TRY(rmdir("a"));
  TRY(rename("out.txt", "a/b/moved.txt"));
  TRY(rename("out.txt", "z"));
  TRY(rename("a", "a/b/c"));
  TRY(rename("sparse.bin", "a"));
  TRY(rename("a", "sparse.bin"));
  TRY(link("a/b/moved.txt", "a/linked"));
  show("a/linked");
  TRY(unlink("a/b/moved.txt"));
  show("a/linked");
  TRY(unlink("a/b/moved.txt"));
  TRY(rmdir("a/linked"));
  TRY(rename("a/b", "a/c"));
  show("a/c/../linked");
  show("./a//c/.");
  show("constructor");
  list(".");
  list("a");
  list("/in");
  list("nowhere");
  mkdir("many", 0777);
  for (int i = 0; i < 300; i++) {
    sprintf(line, "many/a file with a long name, number %d", i);
    fclose(fopen(line, "w"));
  }
  list("many");
  for (int i = 0; i < 300; i += 2) {
    sprintf(line, "many/a file with a long name, number %d", i);
    if (remove(line)) printf("can't remove %s\n", line);
  }
  list("many");
  TRY(remove("a/c"));

  // Time, chance, memory.
  time_t t = 1234567890;
  strftime(line, sizeof line, "%Y-%m-%d %H:%M:%S", gmtime(&t));
  printf("%s, now after: %d\n", line, time(0) > 1700000000);
  struct timespec p, q;
  clock_gettime(CLOCK_MONOTONIC, &p);
  usleep(30000);
  clock_gettime(CLOCK_MONOTONIC, &q);
  double ms = (q.tv_sec - p.tv_sec) * 1e3 + (q.tv_nsec - p.tv_nsec) / 1e6;
  printf("slept: %d\n", ms >= 29 && ms < 1000);
  unsigned char r[64] = {0};
  int other = 0;
  getentropy(r, sizeof r);
  for (int i = 1; i < 64; i++) other += r[i] != r[0];
  printf("random: %d\n", other > 30);
  char *big = malloc(5000000);
  memset(big, 7, 5000000);
  long sum = 0;
  for (int i = 0; i < 5000000; i += 1000) sum += big[i];
  printf("sum %ld\n", sum);
  free(big);

  fprintf(stderr, "to the errors\n");
  f = fopen("kept.txt", "w");
  fputs("kept: \u00fcber", f); // closed by exit
  printf("no end of line");
  exit(7);
}
