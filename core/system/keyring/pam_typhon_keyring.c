/* SPDX-License-Identifier: MIT
 * SPDX-FileCopyrightText: 2026 Love-or-tire
 *
 * After a login with the fingerprint: hands the login keyring's password, which the TPM keeps, to the modules that
 * follow (pam_gnome_keyring), as if it had been typed. With a typed password it does nothing. It never decides
 * whether somebody may log in: it stands as "optional", behind the module that does.
 *
 *   auth  optional  pam_typhon_keyring.so [helper=/path]
 *
 * cc -shared -fPIC -O2 -Wall -Wextra -o pam_typhon_keyring.so pam_typhon_keyring.c -lpam
 */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <string.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define PAM_SM_AUTH
#include <security/pam_ext.h>
#include <security/pam_modules.h>

#define HELPER "/usr/libexec/typhon/keyring-unseal"
#define MAX_SECRET 512
/* A TPM that does not answer must not hold the login up. */
#define WAIT_MS 6000

static long left_ms(const struct timespec *start)
{
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return WAIT_MS - ((now.tv_sec - start->tv_sec) * 1000L + (now.tv_nsec - start->tv_nsec) / 1000000L);
}

PAM_EXTERN int pam_sm_authenticate(pam_handle_t *pamh, int flags, int argc, const char **argv)
{
    const char *helper = HELPER, *user = NULL;
    const void *typed = NULL;
    char secret[MAX_SECRET + 1];
    size_t len = 0;
    int fds[2], status = -1, whole = 0;
    struct timespec start;
    pid_t pid;

    (void)flags;
    for (int i = 0; i < argc; i++)
        if (strncmp(argv[i], "helper=", 7) == 0)
            helper = argv[i] + 7;

    if (pam_get_item(pamh, PAM_AUTHTOK, &typed) == PAM_SUCCESS && typed && *(const char *)typed)
        return PAM_IGNORE;
    if (pam_get_item(pamh, PAM_USER, (const void **)&user) != PAM_SUCCESS || !user || !*user || *user == '-')
        return PAM_IGNORE;
    if (pipe2(fds, O_CLOEXEC) < 0)
        return PAM_IGNORE;

    clock_gettime(CLOCK_MONOTONIC, &start);
    pid = fork();
    if (pid < 0) {
        close(fds[0]);
        close(fds[1]);
        return PAM_IGNORE;
    }
    if (pid == 0) {
        char *const env[] = {"PATH=/usr/sbin:/usr/bin:/sbin:/bin", NULL};
        int null = open("/dev/null", O_RDWR);
        setpgid(0, 0);
        if (null < 0 || dup2(null, 0) < 0 || dup2(null, 2) < 0 || dup2(fds[1], 1) < 0)
            _exit(127);
        execle(helper, helper, user, (char *)NULL, env);
        _exit(127);
    }
    close(fds[1]);

    while (len < MAX_SECRET) {
        struct pollfd p = {.fd = fds[0], .events = POLLIN};
        long left = left_ms(&start);
        int ready = left > 0 ? poll(&p, 1, (int)left) : 0;
        if (ready < 0 && errno == EINTR)
            continue;
        if (ready <= 0)
            break;
        ssize_t n = read(fds[0], secret + len, MAX_SECRET - len);
        if (n < 0 && errno == EINTR)
            continue;
        if (n <= 0) {
            whole = n == 0;
            break;
        }
        len += (size_t)n;
    }
    close(fds[0]);
    if (!whole)
        kill(-pid, SIGKILL), kill(pid, SIGKILL);
    while (waitpid(pid, &status, 0) < 0 && errno == EINTR)
        ;

    if (whole && len > 0 && WIFEXITED(status) && WEXITSTATUS(status) == 0 && !memchr(secret, 0, len)) {
        secret[len] = '\0';
        pam_set_item(pamh, PAM_AUTHTOK, secret); /* PAM keeps, and later wipes, a copy of its own */
    }
    explicit_bzero(secret, sizeof secret);
    return PAM_IGNORE;
}

PAM_EXTERN int pam_sm_setcred(pam_handle_t *pamh, int flags, int argc, const char **argv)
{
    (void)pamh, (void)flags, (void)argc, (void)argv;
    return PAM_IGNORE;
}
