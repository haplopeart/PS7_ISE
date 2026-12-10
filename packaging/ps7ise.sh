#!/bin/sh
# The .deb puts the payload in /opt/ps7ise and this on PATH. PS7_ISE finds the engine next to its
# own executable, so the launcher has to do nothing but name the real one - and `exec` is what
# keeps signals (a session shutdown's SIGTERM, Ctrl+C in a terminal) pointed at the app instead of
# at a shell that would swallow them and leave the engine running.
exec /opt/ps7ise/PS7_ISE "$@"
