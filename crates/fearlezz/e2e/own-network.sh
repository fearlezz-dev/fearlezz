#!/bin/sh
# Runs a program in place of this one, as the same user, on a network with nothing but loopback:
# for tests that open a browser (network.ts beside this, and ee/host-tests). Where Linux does not allow
# that it fails, and says why, before the program starts.
#
# `ip` needs the capabilities in the new network, and what runs there after gets none, also when
# that user is root.
exec unshare --map-current-user --net --keep-caps sh -c \
  'ip link set lo up && exec setpriv --ambient-caps=-all --inh-caps=-all --bounding-set=-all "$@"' sh "$@"
