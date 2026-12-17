# The front end on the THEA1200: the AmigaOS program and its tests on Linux
# (docs/design/thea1200-frontend.md 5.7).

AMIGA_CC ?= $(firstword $(wildcard /workspace/arl-cache/amiga-gcc/current/bin/m68k-amigaos-gcc) m68k-amigaos-gcc)
HOST_CC ?= cc
VASM ?= $(firstword $(wildcard $(dir $(AMIGA_CC))vasmm68k_mot) vasmm68k_mot)
LHA ?= $(firstword $(wildcard /workspace/arl-cache/lhasa/bin/lha) lha)
NDK ?= $(dir $(AMIGA_CC))../m68k-amigaos/ndk-include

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

SLAVES := build/slave/ARLDisk13.slave build/slave/ARLDisk31.slave
WHDLOAD_DEV_SHA256 := f43ca6e5abc228f37d561d3772aa0fa791e900a90a39a0e87b3f78711448d1f4
VASM_FLAGS := -Fhunkexe -nosym -quiet -Islave -Ibuild/slave -Ibuild/whdload/WHDLoad/Include \
	-Ibuild/whdload/WHDLoad/Src/sources -I$(NDK)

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

dist: build/arl $(SLAVES)
	rm -rf dist && mkdir -p dist/ARL
	cp build/arl $(wildcard scripts/*) $(SLAVES) dist/ARL/

# The local runs in Amiberry with the user's Workbench image and ROM (tools/amiga-run.sh), one after
# the other; seldom, as the machine is shared.
e2e: dist build/e2e/wbmode build/ui
	for test in tests/e2e/*.sh; do $$test || exit 1; done

build/e2e/%: tests/e2e/%.c
	@mkdir -p $(@D)
	$(AMIGA_CC) $(AMIGA_FLAGS) -o $@ $<

# The generic slave (slave/README) for Kickstart 1.3 and 3.1. WHDLoad's Kickstart emulation and
# include files come from its developer package, fetched once from WHDLoad's download archive
# (no https there, hence the checksum: WHDLoad 20.1 of 2026-10-13).
slave: $(SLAVES)

build/slave/ARLDisk13.slave: slave/ARLDisk.asm $(wildcard slave/lvo/*.i) build/slave/whdload/kick13.s
	$(VASM) $(VASM_FLAGS) -o $@ $<

build/slave/ARLDisk31.slave: slave/ARLDisk.asm $(wildcard slave/lvo/*.i) build/slave/whdload/kick31.s
	$(VASM) $(VASM_FLAGS) -DKICK31 -o $@ $<

# The emulation with its disk reads going to the slave's _arl_diskload, which reads the images by
# the names of Custom; exactly one call is replaced.
build/slave/whdload/%.s: build/whdload/WHDLoad
	@mkdir -p $(@D)
	sed 's/jsr[[:space:]]*(resload_DiskLoad,a1)/bsr\t_arl_diskload/' \
		build/whdload/WHDLoad/Src/sources/whdload/$*.s >$@.part
	test "$$(grep -c _arl_diskload $@.part)" = 1
	mv $@.part $@

build/whdload/WHDLoad: build/whdload/WHDLoad_dev.lha
	rm -rf $@
	cd $(@D) && $(LHA) -xq WHDLoad_dev.lha
	touch $@

build/whdload/WHDLoad_dev.lha:
	@mkdir -p $(@D)
	curl -fsSL --max-time 300 -o $@.part http://archive.whdload.de/WHDLoad_dev.lha
	echo "$(WHDLOAD_DEV_SHA256)  $@.part" | sha256sum -c --quiet || \
		{ echo "WHDLoad_dev.lha changed: check its new release, then its SHA-256 in amiga/Makefile"; exit 1; }
	mv $@.part $@

clean:
	rm -rf build dist
