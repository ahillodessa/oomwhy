#!/bin/bash

set -eu

[ -d './build' ] || mkdir -p build

g++ -std=c++20 test-oom-app.cpp -o ./build/test-oom

systemd-run --user --scope -p MemoryMax=16M -p MemorySwapMax=0 ./build/test-oom
