"""Run Actions checks with the same standard streams as a clean user shell."""
import os
import sys

# A hosted runner may pass extra open descriptors through bash and Node.
# Start clean before isolation. The application must still reject a worker
# with any extra descriptor, even when a test harness is its parent.
os.closerange(3, 1 << 20)
os.execv("/bin/bash", ["bash", "--noprofile", "--norc", "-eo", "pipefail", sys.argv[1]])
