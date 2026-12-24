# Builds the specification. Needs the `typst` command, or Python with the `typst` package.

TYPST := $(shell command -v typst 2>/dev/null)
PYTHON ?= python3
SOURCES := $(shell find src assets -type f)

.PHONY: all check watch clean

all: dist/index.pdf

dist/index.pdf: $(SOURCES) build.py Makefile
	@mkdir -p dist
ifneq ($(TYPST),)
	$(TYPST) compile --root . --font-path assets/fonts src/index.typ $@
else
	$(PYTHON) build.py --output $@
endif

# The grammar against the library, the examples and the text itself; then references and warnings.
check:
	$(PYTHON) check_grammar.py
	$(PYTHON) build.py --check

watch:
ifneq ($(TYPST),)
	@mkdir -p dist
	$(TYPST) watch --root . --font-path assets/fonts src/index.typ dist/index.pdf
else
	@echo "make watch needs the typst command: https://typst.app"; exit 1
endif

clean:
	rm -rf dist
