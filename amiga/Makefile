# The front end on the THEA1200: the AmigaOS program and its tests on Linux
# (docs/design/thea1200-frontend.md 5.7).

AMIGA_CC ?= $(firstword $(wildcard /workspace/arl-cache/amiga-gcc/current/bin/m68k-amigaos-gcc) m68k-amigaos-gcc)
HOST_CC ?= cc

VERSION := $(shell sed -n 's/^version = "\(.*\)"/\1/p' ../Cargo.toml | head -n 1)
DATE := $(shell date +%-d.%-m.%Y)

COMMON := -std=c99 -Wall -Wextra -Werror -Isrc -DARL_VERSION='"$(VERSION)"' -DARL_DATE='"$(DATE)"'
AMIGA_FLAGS := -noixemul -m68020 -O2 -s $(COMMON)
# -no-pie: a position-independent program can land on the sanitizers' shadow memory (GCC 12 under
# the full address randomisation of recent kernels), which ends in an endless SEGV loop.
HOST_FLAGS := -O1 -g -no-pie -fsanitize=address,undefined -fno-sanitize-recover=all $(COMMON)

# base/, logic/ and ui/ are built for both; sys/ and main.c only for AmigaOS, host/ only for Linux.
PORTABLE := src/cli.c $(wildcard src/base/*.c src/logic/*.c src/ui/*.c src/ui/*/*.c)
HEADERS := $(wildcard src/*.h src/*/*.h src/*/*/*.h)
TESTS := $(wildcard tests/unit/*.c)

.PHONY: arl test shots dist e2e slave clean

arl: build/arl

build/arl: $(PORTABLE) $(wildcard src/sys/*.c) src/main.c $(HEADERS)
	@mkdir -p $(@D)
	$(AMIGA_CC) $(AMIGA_FLAGS) -o $@ $(filter %.c,$^)

test: build/host/tests
	@rm -rf build/host/files && mkdir -p build/host/files
	build/host/tests build/host/files

build/host/tests: $(PORTABLE) $(wildcard src/host/*.c) $(TESTS) $(HEADERS) tests/unit/check.h build/host/tests.inc
	@if grep -rsn '#include "\(logic\|ui\|sys\|host\)/' src/base || grep -rsn '#include "\(ui\|sys\|host\)/' src/logic \
		|| grep -rsn '#include "\(sys\|host\)/' src/ui; then echo "An include crosses the layers (5.2)."; false; fi
	$(HOST_CC) $(HOST_FLAGS) -Ibuild/host -o $@ $(filter %.c,$^)

build/host/tests.inc: $(TESTS)
	@mkdir -p $(@D)
	sed -n 's/^void \(test_[a-z0-9_]*\)(void)$$/TEST(\1)/p' $(TESTS) > $@

# The screens drawn from the sample catalog as pictures in build/shots/, to look at without an
# emulator. UI: ARL's ui/ files (tests/fixtures/ui has one font only), by default build/ui;
# CATALOG: another catalog, e.g. one with pictures at the front end's sizes.
UI ?= build/ui
CATALOG ?= tests/fixtures/catalog
shots: build/host/shots $(UI)
	@rm -rf build/shots && mkdir -p build/shots
	build/host/shots $(UI) $(CATALOG) build/shots

# ARL's ui/ files as stick preparation writes them from assets/, for the shots and the local runs.
build/ui: $(wildcard ../assets/fonts/*.ttf ../assets/ui/icons/*.png) ../crates/arl-media/src/arlf.rs
	cargo run -q --manifest-path ../Cargo.toml -p arl-media --example stick_ui -- $@
	@touch $@

build/host/shots: $(PORTABLE) $(wildcard src/host/*.c) tests/shots/shots.c $(HEADERS)
	@mkdir -p $(@D)
	$(HOST_CC) $(HOST_FLAGS) -o $@ $(filter %.c,$^)

dist: build/arl
	rm -rf dist && mkdir -p dist/ARL
	cp build/arl $(wildcard scripts/*) dist/ARL/

# The local runs in Amiberry with the user's Workbench image and ROM (tools/amiga-run.sh), one after
# the other; seldom, as the machine is shared.
e2e: dist build/e2e/wbmode build/ui
	for test in tests/e2e/*.sh; do $$test || exit 1; done

build/e2e/%: tests/e2e/%.c
	@mkdir -p $(@D)
	$(AMIGA_CC) $(AMIGA_FLAGS) -o $@ $<

slave:
	@echo "make slave builds the generic slave from B12 on."; false

clean:
	rm -rf build dist
