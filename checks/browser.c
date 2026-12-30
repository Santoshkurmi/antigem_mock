/* Local browser-test launcher only. Chromium otherwise probes IPv6 reachability
 * before serving loopback pages. Do not intercept or rewrite destinations. */
#include <errno.h>
#include <seccomp.h>
#include <stdlib.h>
#include <sys/socket.h>
#include <unistd.h>

int main(int argc, char **argv) {
    char *engine = getenv("BROWSER_ENGINE");
    if (argc < 1 || !engine || *engine != '/') return 2;
    scmp_filter_ctx filter = seccomp_init(SCMP_ACT_ALLOW);
    if (!filter ||
        seccomp_rule_add(filter, SCMP_ACT_ERRNO(EAFNOSUPPORT), SCMP_SYS(socket),
                         1, SCMP_A0(SCMP_CMP_EQ, AF_INET6)) ||
        seccomp_load(filter)) return 3;
    seccomp_release(filter);
    /* Fail closed if this process can still create an IPv6 socket. */
    if (socket(AF_INET6, SOCK_DGRAM, 0) != -1 || errno != EAFNOSUPPORT) return 4;
    argv[0] = engine;
    execv(engine, argv);
    return 5;
}
