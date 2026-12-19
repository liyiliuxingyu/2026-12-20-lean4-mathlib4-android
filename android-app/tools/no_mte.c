#include <sys/prctl.h>
#include <unistd.h>
#include <stdio.h>
#ifndef PR_SET_TAGGED_ADDR_CTRL
#define PR_SET_TAGGED_ADDR_CTRL 55
#endif
int main(int argc, char** argv) {
    long r = prctl(PR_SET_TAGGED_ADDR_CTRL, 0, 0, 0, 0);
    fprintf(stderr, "[no_mte] prctl=%ld\n", r);
    if (argc < 2) return 2;
    execv(argv[1], &argv[1]);
    perror("execv");
    return 111;
}
