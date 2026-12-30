# Source only from the isolated Linux checks. No change to user browser settings.
[[ "$CHROMIUM" == /* && -x "$CHROMIUM" ]]
export BROWSER_ENGINE="$CHROMIUM"
export CHROMIUM="$TMPDIR/browser"
cc -std=c11 -Wall -Wextra -Werror checks/browser.c -lseccomp -o "$CHROMIUM"
